//! Precision calculation and scientific/clinical formula evaluation.
//!
//! Provides safe arithmetic evaluation, unit conversions, and standardized
//! clinical formulas (Creatinine Clearance, BMI, BSA, MAP, GFR, CHADS2-VASc)
//! for engineering, medical, and educational problem-solving.

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CalcResult {
    pub expression: String,
    pub value: f64,
    pub formatted: String,
    pub explanation: Option<String>,
}

/// Safely evaluate an arithmetic expression or specialized clinical/scientific formula.
pub fn evaluate_expression(expr: &str) -> Result<CalcResult, String> {
    let trimmed = expr.trim();
    if trimmed.is_empty() {
        return Err("Empty expression".to_string());
    }

    let lower = trimmed.to_lowercase();

    // Check for clinical formula: crcl(age, weight_kg, scr, is_female)
    if lower.starts_with("crcl(") && lower.ends_with(')') {
        return evaluate_crcl(&lower[5..lower.len() - 1]);
    }

    // Check for clinical formula: bmi(weight_kg, height_cm)
    if lower.starts_with("bmi(") && lower.ends_with(')') {
        return evaluate_bmi(&lower[4..lower.len() - 1]);
    }

    // Check for clinical formula: bsa(weight_kg, height_cm)
    if lower.starts_with("bsa(") && lower.ends_with(')') {
        return evaluate_bsa(&lower[4..lower.len() - 1]);
    }

    // Check for clinical formula: map(sbp, dbp)
    if lower.starts_with("map(") && lower.ends_with(')') {
        return evaluate_map(&lower[4..lower.len() - 1]);
    }

    // Check for clinical formula: gfr(age, scr, is_female)
    if lower.starts_with("gfr(") && lower.ends_with(')') {
        return evaluate_gfr(&lower[4..lower.len() - 1]);
    }

    // Check for clinical formula: chads_vasc(c, h, a2, d, s2, v, a, sc)
    if lower.starts_with("chads_vasc(") && lower.ends_with(')') {
        return evaluate_chads_vasc(&lower[11..lower.len() - 1]);
    }

    // Check for temperature conversion: c_to_f(c) or f_to_c(f)
    if lower.starts_with("c_to_f(") && lower.ends_with(')') {
        let val: f64 = lower[7..lower.len() - 1].trim().parse().map_err(|_| "Invalid number")?;
        let res = (val * 9.0 / 5.0) + 32.0;
        return Ok(CalcResult {
            expression: format!("{val}°C to °F"),
            value: res,
            formatted: format!("{res:.1}°F"),
            explanation: Some(format!("({val}°C × 9/5) + 32 = {res:.1}°F")),
        });
    }

    if lower.starts_with("f_to_c(") && lower.ends_with(')') {
        let val: f64 = lower[7..lower.len() - 1].trim().parse().map_err(|_| "Invalid number")?;
        let res = (val - 32.0) * 5.0 / 9.0;
        return Ok(CalcResult {
            expression: format!("{val}°F to °C"),
            value: res,
            formatted: format!("{res:.1}°C"),
            explanation: Some(format!("({val}°F - 32) × 5/9 = {res:.1}°C")),
        });
    }

    // Check for weight conversion: kg_to_lbs(kg) or lbs_to_kg(lbs)
    if lower.starts_with("kg_to_lbs(") && lower.ends_with(')') {
        let val: f64 = lower[10..lower.len() - 1].trim().parse().map_err(|_| "Invalid number")?;
        let res = val * 2.20462;
        return Ok(CalcResult {
            expression: format!("{val} kg to lbs"),
            value: res,
            formatted: format!("{res:.2} lbs"),
            explanation: Some(format!("{val} kg × 2.20462 = {res:.2} lbs")),
        });
    }

    if lower.starts_with("lbs_to_kg(") && lower.ends_with(')') {
        let val: f64 = lower[10..lower.len() - 1].trim().parse().map_err(|_| "Invalid number")?;
        let res = val / 2.20462;
        return Ok(CalcResult {
            expression: format!("{val} lbs to kg"),
            value: res,
            formatted: format!("{res:.2} kg"),
            explanation: Some(format!("{val} lbs ÷ 2.20462 = {res:.2} kg")),
        });
    }

    // Check for length conversion: cm_to_in(cm) or in_to_cm(in)
    if lower.starts_with("cm_to_in(") && lower.ends_with(')') {
        let val: f64 = lower[9..lower.len() - 1].trim().parse().map_err(|_| "Invalid number")?;
        let res = val / 2.54;
        return Ok(CalcResult {
            expression: format!("{val} cm to in"),
            value: res,
            formatted: format!("{res:.2} in"),
            explanation: Some(format!("{val} cm ÷ 2.54 = {res:.2} inches")),
        });
    }

    if lower.starts_with("in_to_cm(") && lower.ends_with(')') {
        let val: f64 = lower[9..lower.len() - 1].trim().parse().map_err(|_| "Invalid number")?;
        let res = val * 2.54;
        return Ok(CalcResult {
            expression: format!("{val} in to cm"),
            value: res,
            formatted: format!("{res:.2} cm"),
            explanation: Some(format!("{val} in × 2.54 = {res:.2} cm")),
        });
    }

    // General arithmetic evaluation
    let mut parser = Parser::new(trimmed);
    let val = parser.parse_expr()?;
    if parser.has_more() {
        return Err(format!("Unexpected token at position {}", parser.pos));
    }

    let formatted = if (val.fract()).abs() < 1e-9 {
        format!("{:.0}", val)
    } else {
        format!("{:.4}", val).trim_end_matches('0').trim_end_matches('.').to_string()
    };

    Ok(CalcResult {
        expression: trimmed.to_string(),
        value: val,
        formatted,
        explanation: None,
    })
}

fn evaluate_crcl(args_str: &str) -> Result<CalcResult, String> {
    let parts: Vec<&str> = args_str.split(',').map(|s| s.trim()).collect();
    if parts.len() < 3 || parts.len() > 4 {
        return Err("Usage: crcl(age_years, weight_kg, serum_creatinine_mg_dl, [is_female: true/false])".to_string());
    }

    let age: f64 = parts[0].parse().map_err(|_| "Invalid age")?;
    let weight: f64 = parts[1].parse().map_err(|_| "Invalid weight in kg")?;
    let scr: f64 = parts[2].parse().map_err(|_| "Invalid serum creatinine in mg/dL")?;
    if scr <= 0.0 {
        return Err("Serum creatinine must be > 0".to_string());
    }

    let is_female = if parts.len() == 4 {
        parts[3] == "true" || parts[3] == "1" || parts[3] == "female" || parts[3] == "f"
    } else {
        false
    };

    // Cockcroft-Gault equation: [(140 - Age) * Weight] / (72 * SCr) * (0.85 if female)
    let factor = if is_female { 0.85 } else { 1.0 };
    let crcl = (((140.0 - age) * weight) / (72.0 * scr)) * factor;

    let explanation = format!(
        "Cockcroft-Gault Equation: [(140 - {age}) × {weight} kg] / [72 × {scr} mg/dL]{} = {:.1} mL/min",
        if is_female { " × 0.85 (female factor)" } else { "" },
        crcl
    );

    Ok(CalcResult {
        expression: format!("crcl(age={age}, weight={weight}kg, scr={scr}mg/dL, female={is_female})"),
        value: crcl,
        formatted: format!("{:.1} mL/min", crcl),
        explanation: Some(explanation),
    })
}

fn evaluate_bmi(args_str: &str) -> Result<CalcResult, String> {
    let parts: Vec<&str> = args_str.split(',').map(|s| s.trim()).collect();
    if parts.len() != 2 {
        return Err("Usage: bmi(weight_kg, height_cm)".to_string());
    }

    let weight: f64 = parts[0].parse().map_err(|_| "Invalid weight in kg")?;
    let height_cm: f64 = parts[1].parse().map_err(|_| "Invalid height in cm")?;
    if height_cm <= 0.0 {
        return Err("Height must be > 0".to_string());
    }

    let height_m = height_cm / 100.0;
    let bmi = weight / (height_m * height_m);

    let category = if bmi < 18.5 {
        "Underweight"
    } else if bmi < 25.0 {
        "Normal weight"
    } else if bmi < 30.0 {
        "Overweight"
    } else {
        "Obese"
    };

    let explanation = format!(
        "BMI = {weight} kg / ({height_m:.2} m)² = {bmi:.1} kg/m² ({category})",
    );

    Ok(CalcResult {
        expression: format!("bmi(weight={weight}kg, height={height_cm}cm)"),
        value: bmi,
        formatted: format!("{:.1} kg/m² ({category})", bmi),
        explanation: Some(explanation),
    })
}

fn evaluate_bsa(args_str: &str) -> Result<CalcResult, String> {
    let parts: Vec<&str> = args_str.split(',').map(|s| s.trim()).collect();
    if parts.len() != 2 {
        return Err("Usage: bsa(weight_kg, height_cm)".to_string());
    }

    let weight: f64 = parts[0].parse().map_err(|_| "Invalid weight in kg")?;
    let height_cm: f64 = parts[1].parse().map_err(|_| "Invalid height in cm")?;

    // Mosteller formula: sqrt((height_cm * weight_kg) / 3600)
    let bsa = ((height_cm * weight) / 3600.0).sqrt();

    let explanation = format!(
        "Mosteller Formula: √(({height_cm} cm × {weight} kg) / 3600) = {bsa:.2} m²"
    );

    Ok(CalcResult {
        expression: format!("bsa(weight={weight}kg, height={height_cm}cm)"),
        value: bsa,
        formatted: format!("{:.2} m²", bsa),
        explanation: Some(explanation),
    })
}

fn evaluate_map(args_str: &str) -> Result<CalcResult, String> {
    let parts: Vec<&str> = args_str.split(',').map(|s| s.trim()).collect();
    if parts.len() != 2 {
        return Err("Usage: map(sbp, dbp)".to_string());
    }

    let sbp: f64 = parts[0].parse().map_err(|_| "Invalid systolic blood pressure (SBP)")?;
    let dbp: f64 = parts[1].parse().map_err(|_| "Invalid diastolic blood pressure (DBP)")?;

    // Mean Arterial Pressure = (2 * DBP + SBP) / 3
    let map = (2.0 * dbp + sbp) / 3.0;

    let target_status = if map >= 65.0 {
        "Adequate organ perfusion (≥65 mmHg)"
    } else {
        "Low perfusion (<65 mmHg - risk of ischemia)"
    };

    let explanation = format!(
        "Mean Arterial Pressure: (2 × {dbp} DBP + {sbp} SBP) / 3 = {map:.1} mmHg ({target_status})"
    );

    Ok(CalcResult {
        expression: format!("map(sbp={sbp}, dbp={dbp})"),
        value: map,
        formatted: format!("{:.1} mmHg", map),
        explanation: Some(explanation),
    })
}

fn evaluate_gfr(args_str: &str) -> Result<CalcResult, String> {
    let parts: Vec<&str> = args_str.split(',').map(|s| s.trim()).collect();
    if parts.len() < 3 || parts.len() > 4 {
        return Err("Usage: gfr(age, serum_creatinine_mg_dl, is_female)".to_string());
    }

    let age: f64 = parts[0].parse().map_err(|_| "Invalid age")?;
    let scr: f64 = parts[1].parse().map_err(|_| "Invalid serum creatinine in mg/dL")?;
    if scr <= 0.0 {
        return Err("Serum creatinine must be > 0".to_string());
    }

    let is_female = parts[2] == "true" || parts[2] == "1" || parts[2] == "female" || parts[2] == "f";

    // CKD-EPI equation simplified (2021 refit without race)
    let kappa = if is_female { 0.7 } else { 0.9 };
    let alpha = if is_female { -0.241 } else { -0.302 };
    let sex_factor = if is_female { 1.012 } else { 1.0 };

    let scr_ratio = scr / kappa;
    let min_ratio = scr_ratio.min(1.0);
    let max_ratio = scr_ratio.max(1.0);

    let gfr = 142.0 * min_ratio.powf(alpha) * max_ratio.powf(-1.200) * (0.9938f64).powf(age) * sex_factor;

    let stage = if gfr >= 90.0 {
        "G1 (Normal or high kidney function)"
    } else if gfr >= 60.0 {
        "G2 (Mildly decreased)"
    } else if gfr >= 45.0 {
        "G3a (Mild to moderately decreased)"
    } else if gfr >= 30.0 {
        "G3b (Moderately to severely decreased)"
    } else if gfr >= 15.0 {
        "G4 (Severely decreased)"
    } else {
        "G5 (Kidney failure)"
    };

    let explanation = format!(
        "CKD-EPI (2021) eGFR: {gfr:.1} mL/min/1.73m² ({stage})"
    );

    Ok(CalcResult {
        expression: format!("gfr(age={age}, scr={scr}, female={is_female})"),
        value: gfr,
        formatted: format!("{:.1} mL/min/1.73m² ({stage})", gfr),
        explanation: Some(explanation),
    })
}

fn evaluate_chads_vasc(args_str: &str) -> Result<CalcResult, String> {
    let parts: Vec<&str> = args_str.split(',').map(|s| s.trim()).collect();
    if parts.len() < 7 {
        return Err("Usage: chads_vasc(chf, htn, age>=75, dm, stroke_tia, vascular_disease, age_65_74, female)".to_string());
    }

    let mut score = 0;
    // C - Congestive Heart Failure (+1)
    if parse_bool(parts[0]) { score += 1; }
    // H - Hypertension (+1)
    if parse_bool(parts[1]) { score += 1; }
    // A2 - Age >= 75 (+2)
    if parse_bool(parts[2]) { score += 2; }
    // D - Diabetes (+1)
    if parse_bool(parts[3]) { score += 1; }
    // S2 - Stroke / TIA / Thromboembolism history (+2)
    if parse_bool(parts[4]) { score += 2; }
    // V - Vascular disease (+1)
    if parse_bool(parts[5]) { score += 1; }
    // A - Age 65-74 (+1)
    if parse_bool(parts[6]) { score += 1; }
    // Sc - Sex category (female = +1)
    if parts.len() > 7 && parse_bool(parts[7]) { score += 1; }

    let risk_strat = match score {
        0 => "Low stroke risk (Anticoagulation typically not recommended)",
        1 => "Low-moderate stroke risk (Consider oral anticoagulation)",
        _ => "Moderate to high stroke risk (Oral anticoagulation strongly recommended unless contraindicated)",
    };

    let explanation = format!(
        "CHA₂DS₂-VASc Score: {score} points. Stratification: {risk_strat}"
    );

    Ok(CalcResult {
        expression: "chads_vasc(...)".to_string(),
        value: score as f64,
        formatted: format!("{score} pts ({risk_strat})"),
        explanation: Some(explanation),
    })
}

fn parse_bool(val: &str) -> bool {
    matches!(val.to_lowercase().as_str(), "true" | "1" | "yes" | "y" | "t")
}

// ─────────────────────────────────────────────
// Safe Recursive-Descent Math Parser
// ─────────────────────────────────────────────

struct Parser<'a> {
    chars: Vec<char>,
    pos: usize,
    _phantom: std::marker::PhantomData<&'a str>,
}

impl<'a> Parser<'a> {
    fn new(input: &'a str) -> Self {
        Self {
            chars: input.chars().collect(),
            pos: 0,
            _phantom: std::marker::PhantomData,
        }
    }

    fn has_more(&mut self) -> bool {
        self.skip_whitespace();
        self.pos < self.chars.len()
    }

    fn skip_whitespace(&mut self) {
        while self.pos < self.chars.len() && self.chars[self.pos].is_whitespace() {
            self.pos += 1;
        }
    }

    fn parse_expr(&mut self) -> Result<f64, String> {
        let mut left = self.parse_term()?;
        self.skip_whitespace();
        while self.pos < self.chars.len() {
            match self.chars[self.pos] {
                '+' => {
                    self.pos += 1;
                    left += self.parse_term()?;
                }
                '-' => {
                    self.pos += 1;
                    left -= self.parse_term()?;
                }
                _ => break,
            }
            self.skip_whitespace();
        }
        Ok(left)
    }

    fn parse_term(&mut self) -> Result<f64, String> {
        let mut left = self.parse_power()?;
        self.skip_whitespace();
        while self.pos < self.chars.len() {
            match self.chars[self.pos] {
                '*' => {
                    self.pos += 1;
                    left *= self.parse_power()?;
                }
                '/' => {
                    self.pos += 1;
                    let denom = self.parse_power()?;
                    if denom.abs() < 1e-12 {
                        return Err("Division by zero".to_string());
                    }
                    left /= denom;
                }
                '%' => {
                    self.pos += 1;
                    let denom = self.parse_power()?;
                    if denom.abs() < 1e-12 {
                        return Err("Modulo by zero".to_string());
                    }
                    left %= denom;
                }
                _ => break,
            }
            self.skip_whitespace();
        }
        Ok(left)
    }

    fn parse_power(&mut self) -> Result<f64, String> {
        let base = self.parse_factor()?;
        self.skip_whitespace();
        if self.pos < self.chars.len() && self.chars[self.pos] == '^' {
            self.pos += 1;
            let exponent = self.parse_power()?;
            Ok(base.powf(exponent))
        } else {
            Ok(base)
        }
    }

    fn parse_factor(&mut self) -> Result<f64, String> {
        self.skip_whitespace();
        if self.pos >= self.chars.len() {
            return Err("Unexpected end of expression".to_string());
        }

        // Unary minus or plus
        if self.chars[self.pos] == '-' {
            self.pos += 1;
            return Ok(-self.parse_factor()?);
        }
        if self.chars[self.pos] == '+' {
            self.pos += 1;
            return self.parse_factor();
        }

        // Parentheses
        if self.chars[self.pos] == '(' {
            self.pos += 1;
            let val = self.parse_expr()?;
            self.skip_whitespace();
            if self.pos >= self.chars.len() || self.chars[self.pos] != ')' {
                return Err("Missing closing ')'".to_string());
            }
            self.pos += 1;
            return Ok(val);
        }

        // Named constants or functions
        if self.chars[self.pos].is_alphabetic() {
            let start = self.pos;
            while self.pos < self.chars.len() && (self.chars[self.pos].is_alphanumeric() || self.chars[self.pos] == '_') {
                self.pos += 1;
            }
            let name: String = self.chars[start..self.pos].iter().collect();
            let lower = name.to_lowercase();

            // Constants
            match lower.as_str() {
                "pi" => return Ok(std::f64::consts::PI),
                "e" => return Ok(std::f64::consts::E),
                _ => {}
            }

            // Function call
            self.skip_whitespace();
            if self.pos >= self.chars.len() || self.chars[self.pos] != '(' {
                return Err(format!("Unknown identifier '{name}'"));
            }
            self.pos += 1;
            let arg = self.parse_expr()?;
            self.skip_whitespace();
            if self.pos >= self.chars.len() || self.chars[self.pos] != ')' {
                return Err(format!("Missing closing ')' for function '{name}'"));
            }
            self.pos += 1;

            return match lower.as_str() {
                "sqrt" => {
                    if arg < 0.0 {
                        Err("Square root of negative number".to_string())
                    } else {
                        Ok(arg.sqrt())
                    }
                }
                "abs" => Ok(arg.abs()),
                "ln" => {
                    if arg <= 0.0 {
                        Err("Logarithm of non-positive number".to_string())
                    } else {
                        Ok(arg.ln())
                    }
                }
                "log10" | "log" => {
                    if arg <= 0.0 {
                        Err("Logarithm of non-positive number".to_string())
                    } else {
                        Ok(arg.log10())
                    }
                }
                "round" => Ok(arg.round()),
                "floor" => Ok(arg.floor()),
                "ceil" => Ok(arg.ceil()),
                "sin" => Ok(arg.sin()),
                "cos" => Ok(arg.cos()),
                "tan" => Ok(arg.tan()),
                unknown => Err(format!("Unknown math function '{unknown}'")),
            };
        }

        // Numeric literals
        let start = self.pos;
        let mut has_dot = false;
        while self.pos < self.chars.len() && (self.chars[self.pos].is_ascii_digit() || self.chars[self.pos] == '.') {
            if self.chars[self.pos] == '.' {
                if has_dot {
                    return Err("Multiple decimal points in number".to_string());
                }
                has_dot = true;
            }
            self.pos += 1;
        }

        if start == self.pos {
            return Err(format!("Unexpected character '{}'", self.chars[self.pos]));
        }

        let num_str: String = self.chars[start..self.pos].iter().collect();
        num_str.parse::<f64>().map_err(|e| format!("Invalid number '{num_str}': {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evaluates_basic_arithmetic() {
        assert_eq!(evaluate_expression("2 + 2").unwrap().value, 4.0);
        assert_eq!(evaluate_expression("10 - 3 * 2").unwrap().value, 4.0);
        assert_eq!(evaluate_expression("(10 - 3) * 2").unwrap().value, 14.0);
        assert_eq!(evaluate_expression("2 ^ 3").unwrap().value, 8.0);
        assert_eq!(evaluate_expression("sqrt(16)").unwrap().value, 4.0);
    }

    #[test]
    fn evaluates_cockcroft_gault_crcl() {
        let res = evaluate_expression("crcl(60, 70, 1.0, false)").unwrap();
        assert!((res.value - 77.777).abs() < 0.01);
        assert!(res.formatted.contains("77.8 mL/min"));

        let res_f = evaluate_expression("crcl(60, 70, 1.0, true)").unwrap();
        assert!((res_f.value - (77.777 * 0.85)).abs() < 0.01);
    }

    #[test]
    fn evaluates_bmi() {
        let res = evaluate_expression("bmi(70, 175)").unwrap();
        assert!((res.value - 22.86).abs() < 0.05);
        assert!(res.formatted.contains("Normal weight"));
    }

    #[test]
    fn evaluates_map() {
        // SBP=120, DBP=80 -> (2*80 + 120)/3 = 280/3 = 93.33 mmHg
        let res = evaluate_expression("map(120, 80)").unwrap();
        assert!((res.value - 93.33).abs() < 0.05);
        assert!(res.formatted.contains("93.3 mmHg"));
    }

    #[test]
    fn evaluates_conversions() {
        let c = evaluate_expression("c_to_f(100)").unwrap();
        assert_eq!(c.value, 212.0);

        let kg = evaluate_expression("kg_to_lbs(10)").unwrap();
        assert!((kg.value - 22.0462).abs() < 0.01);
    }

    #[test]
    fn evaluates_chads_vasc() {
        let res = evaluate_expression("chads_vasc(1, 1, 0, 1, 0, 0, 0, 0)").unwrap();
        assert_eq!(res.value, 3.0);
    }
}
