# Risk notes

| Risk | Mitigation in code | What remains |
|---|---|---|
| Issuer key compromise | Circuit breaker bounds each signed move; admin pause and key rotation | A thief can walk the price down step by step. There is no cumulative rate limit |
| Admin compromise | none | `force_nav` can set any price. Use a multisig or timelocked admin |
| Stale NAV | Haircut after `max_age`, nothing after `hard_max_age`; Blend rejects > 24 h | Weekends and holidays need a fresh signed report at least daily |
| Real NAV drop beyond the breaker | `force_nav` after review | Liquidations are delayed until an admin acts |
| Redemption closed or short of cash | `liquidate` reverts atomically | The auction stays open and may decay into bad debt |
| Keeper misbehaviour | Allow-list; `min_profit >= 0`, so a call cannot lose capital | A keeper can choose a bad moment and leave profit on the table |
| De-peg of the debt asset | none | Monitor and pause |
| Issuer revokes authorization | none | Pool actions on the fund token fail. Agree on this with the issuer first |

Collateral factors: see [ballast-simulation](https://github.com/Ballast667/ballast-simulation).
