# OpenRouter token-usage baseline

Captured 2026-12-07 from `GET https://openrouter.ai/api/v1/activity`, the
account-level activity API. Reproduce with:

```powershell
.\tools\openrouter-activity.ps1 -Days 7
.\tools\openrouter-activity.ps1 -Days 7 -Json > target\openrouter-baseline.json
```

The script reads `OPENROUTER_MANAGEMENT_KEY` from the process environment. The
raw JSON snapshot stays under `target/` and is not committed.

## Per day

| Date | Requests | Prompt tokens | Cached | Completion | Reasoning share | Cost |
|---|---:|---:|---:|---:|---:|---:|
| 2026-12-03 | 1,783 | 102.7M | 97.2% | 1.04M | 80.1% | $1.63 |
| 2026-12-04 | 3,244 | 542.0M | 99.1% | 1.34M | 63.7% | $0.90 |
| 2026-12-05 | 4,982 | 756.6M | 94.8% | 2.87M | 55.6% | $3.43 |
| 2026-12-06 | 10,639 | 1,173.3M | 94.9% | 6.47M | 56.6% | $7.09 |
| 2026-12-07 | 11,055 | 1,222.3M | 96.6% | 7.89M | 62.3% | $7.86 |

## Per model/provider (5 days)

| Model / provider | Requests | Prompt | Cached | Cost |
|---|---:|---:|---:|---:|
| DeepSeek v4.1 flash / `pareto-inference/fp8` | 12,396 | 1.47B | 97.4% | $7.61 |
| DeepSeek v4.1 flash / `ambient/fp4` | 8,184 | 859M | 90.4% | $6.92 |
| DeepSeek v4.1 flash / `cohere/fp8` | 4,113 | 375M | 96.2% | $2.28 |
| DeepSeek v4.1 flash / `sail-research/fp4/us` | 5,835 | 1.03B | 98.8% | $1.75 |
| DeepSeek v4.1 flash / `coreweave/fp8` | 536 | 21M | 95.4% | $0.91 |
| Claude Opus 5.5 / `claude-on-aws` | 44 | 1.63M | 96.6% | $0.80 |
| DeepSeek v4.1 flash / `wafer/us` | 274 | 17.5M | 97.2% | $0.39 |
| z-ai/glm-5.3-flash / `relace/fp4` | 278 | 7.5M | 92.1% | $0.23 |
| DeepSeek v4.1 flash / `relace/fp4` | 15 | 1.1M | 85.9% | $0.01 |
| DeepSeek v4.1 flash / `sail-research/fp4` | 28 | 7.0M | 99.2% | $0.01 |

## Observations

> **The provider mix is historical.** The five-day window includes traffic from
> before the `deepseek-sweet-spot` preset was narrowed. Its designated version
> 24 (2026-12-07 03:24 UTC) allows only `pareto-inference/fp8`,
> `cohere/fp8`, and `tenstorrent/fp8`, with `allow_fallbacks: true` falling back
> within that set. The extra endpoints below (`ambient/fp4`,
> `sail-research`, `coreweave`, `wafer`, `relace`) come from earlier preset
> versions. Re-measure after a full post-update day.

- Prompt caching is already effective: 94.8% to 99.1% per day. The lever is
  requests multiplied by context, not cache enablement.
- The window shows wider provider sprawl than the tuning doc assumed: eight
  DeepSeek endpoints, not two. `ambient/fp4` is the cache outlier (90.4%) and
  the second-largest cost; `sail-research/fp4/us` has the best cache ratio
  (98.8%). Both predate the three-provider preset.
- It is not one model. Claude Opus 5.5 (44 requests) and GLM 5.3 flash
  (278 requests) also appear; the Opus calls are worth tracing.
- Reasoning is 56% to 80% of completion tokens per day, matching the tuning
  doc's 63% observation.
