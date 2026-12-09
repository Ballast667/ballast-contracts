# Choosing a collateral factor

[ballast-simulation](https://github.com/Ballast667/ballast-simulation) runs a Monte Carlo model of a Blend-style
pool with a money-market fund token as collateral, under six scenarios: baseline, 3% and 12% NAV shocks, a 10% drop
with T+2 redemption, a two-day oracle outage, and gated redemption with a DEX exit at 3% slippage.

```sh
python -m sim.report      # writes reports/mmf-collateral-factor.md, deterministic for a given seed
```

The current report suggests **0.94** as the highest factor whose p99 bad debt stays at or below 0.5% of borrowed
value in every scenario, and **0.90** as the highest with zero bad debt in every scenario. The oracle outage is the
binding scenario.

The model is daily, borrowers do not top up, and shock sizes are assumptions. Fit them to the fund's own NAV history
before choosing a factor for a pool. See the report for the full tables.
