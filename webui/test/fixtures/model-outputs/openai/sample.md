Here is a financial DCF scenario and line trend with JSON5 quirks (comments and trailing commas):

```chart
{
  // OpenAI-style relaxed JSON
  type: 'line',
  title: 'Monthly Active Workspaces',
  xAxis: 'Month',
  yAxis: 'Count',
  data: [
    { month: 'Jan', active: 1200, },
    { month: 'Feb', active: 1580, },
    { month: 'Mar', active: 2140, },
  ],
}
```

```finance
{
  revenue: 15,
  growth: 30,
  margin: 22,
  discount: 10,
  terminal: 3,
}
```
