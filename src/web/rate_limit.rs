//! Per-IP token-bucket rate limiting for the local HTTP API.
//!
//! The API can execute shell commands with the server's privileges, so a
//! runaway client (reconnect storm, stuck polling loop, malicious page on a
//! loopback origin) must not be able to saturate it. Each peer IP gets a
//! bucket of `burst` requests that refills at `refill_per_sec`.
//!
//! Configuration (environment, read once):
//! - `NEXUS_RATE_LIMIT` - sustained requests/second per IP (default 100;
//!   `0` disables limiting).
//! - `NEXUS_RATE_BURST` - bucket size / allowed burst (default 300).

use std::collections::HashMap;
use std::net::IpAddr;
use std::time::{Duration, Instant};

use parking_lot::Mutex;

/// One token bucket per peer.
#[derive(Debug)]
struct Bucket {
    tokens: f64,
    last_refill: Instant,
}

/// Thread-safe per-IP token-bucket limiter.
#[derive(Debug)]
pub struct RateLimiter {
    buckets: Mutex<HashMap<IpAddr, Bucket>>,
    burst: f64,
    refill_per_sec: f64,
}

impl RateLimiter {
    /// `burst` is the bucket size, `refill_per_sec` the sustained rate.
    /// A non-positive `refill_per_sec` disables limiting entirely.
    pub fn new(burst: u32, refill_per_sec: f64) -> Self {
        Self {
            buckets: Mutex::new(HashMap::new()),
            burst: f64::from(burst.max(1)),
            refill_per_sec,
        }
    }

    /// Limiter from the environment (`NEXUS_RATE_LIMIT` / `NEXUS_RATE_BURST`).
    pub fn from_env() -> Self {
        let refill = std::env::var("NEXUS_RATE_LIMIT")
            .ok()
            .and_then(|v| v.trim().parse::<f64>().ok())
            .unwrap_or(100.0);
        let burst = std::env::var("NEXUS_RATE_BURST")
            .ok()
            .and_then(|v| v.trim().parse::<u32>().ok())
            .unwrap_or(300);
        Self::new(burst, refill)
    }

    /// Whether limiting is active (`NEXUS_RATE_LIMIT=0` disables it).
    pub fn enabled(&self) -> bool {
        self.refill_per_sec > 0.0
    }

    /// Take one token for `ip`. Returns `false` when the bucket is empty.
    pub fn check(&self, ip: IpAddr) -> bool {
        self.check_at(ip, Instant::now())
    }

    /// Clock-injected core, so tests never sleep.
    fn check_at(&self, ip: IpAddr, now: Instant) -> bool {
        if !self.enabled() {
            return true;
        }
        let mut buckets = self.buckets.lock();

        // Bound the map: loopback + a handful of proxies is all we expect.
        // Drop stale entries instead of growing forever under spoofed peers.
        if buckets.len() > 1024 {
            buckets.retain(|_, b| now.duration_since(b.last_refill) < Duration::from_secs(60));
        }

        let bucket = buckets.entry(ip).or_insert(Bucket {
            tokens: self.burst,
            last_refill: now,
        });
        let elapsed = now.duration_since(bucket.last_refill).as_secs_f64();
        bucket.tokens = (bucket.tokens + elapsed * self.refill_per_sec).min(self.burst);
        bucket.last_refill = now;
        if bucket.tokens >= 1.0 {
            bucket.tokens -= 1.0;
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;

    fn ip(last: u8) -> IpAddr {
        IpAddr::V4(Ipv4Addr::new(127, 0, 0, last))
    }

    #[test]
    fn burst_is_allowed_then_rejected() {
        let limiter = RateLimiter::new(3, 1.0);
        let now = Instant::now();
        assert!(limiter.check_at(ip(1), now));
        assert!(limiter.check_at(ip(1), now));
        assert!(limiter.check_at(ip(1), now));
        assert!(!limiter.check_at(ip(1), now));
        // Another peer has its own bucket.
        assert!(limiter.check_at(ip(2), now));
    }

    #[test]
    fn bucket_refills_over_time_capped_at_burst() {
        let limiter = RateLimiter::new(2, 10.0);
        let start = Instant::now();
        assert!(limiter.check_at(ip(1), start));
        assert!(limiter.check_at(ip(1), start));
        assert!(!limiter.check_at(ip(1), start));
        // 100ms at 10/s = one token back.
        assert!(limiter.check_at(ip(1), start + Duration::from_millis(100)));
        assert!(!limiter.check_at(ip(1), start + Duration::from_millis(100)));
        // Long idle never exceeds the burst.
        let later = start + Duration::from_secs(60);
        assert!(limiter.check_at(ip(1), later));
        assert!(limiter.check_at(ip(1), later));
        assert!(!limiter.check_at(ip(1), later));
    }

    #[test]
    fn zero_rate_disables_limiting() {
        let limiter = RateLimiter::new(1, 0.0);
        assert!(!limiter.enabled());
        let now = Instant::now();
        for _ in 0..1000 {
            assert!(limiter.check_at(ip(1), now));
        }
    }
}
