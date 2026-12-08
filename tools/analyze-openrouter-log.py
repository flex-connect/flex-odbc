#!/usr/bin/env python3
"""Analyze an OpenRouter activity CSV export.

Usage: python tools/analyze-openrouter-log.py <export.csv>

Requires pandas. Column names are guessed because OpenRouter exports change;
check the 'COLUMNS USED' block. The export is account activity, so it stays
local: do not commit it to this public repository.
"""
import sys

if len(sys.argv) < 2:
    sys.exit("usage: python tools/analyze-openrouter-log.py <export.csv>")

try:
    import pandas as pd
except ImportError:
    sys.exit("this tool requires pandas: pip install pandas")

df = pd.read_csv(sys.argv[1])
print("columns:", list(df.columns)); print("rows:", len(df))
def pick(*subs, exclude=()):
    for c in df.columns:
        l = c.lower()
        if all(s in l for s in subs) and not any(e in l for e in exclude): return c
c = dict(
 time = pick('created') or pick('time') or pick('date'),
 model = pick('model') ,
 prompt = pick('tokens','prompt') or pick('prompt','tokens') or pick('input','tokens'),
 comp = pick('tokens','completion') or pick('completion','tokens') or pick('output','tokens'),
 reason = pick('reasoning'),
 cached = pick('cached') or pick('cache','read'),
 cwrite = pick('cache','write'),
 cost = pick('cost','total') or pick('cost', exclude=('cache','web','file','byok')),
 cost_cache = pick('cost','cache'),
)
print("COLUMNS USED:", c)
for k in ('prompt','comp','reason','cached','cwrite','cost','cost_cache'):
    if c[k]: df[c[k]] = pd.to_numeric(df[c[k]], errors='coerce').fillna(0)
if c['time']: df['_t'] = pd.to_datetime(df[c['time']], errors='coerce', utc=True).dt.tz_convert('America/New_York'); df['_day'] = df['_t'].dt.date
g = df.groupby(c['model'])
def summ(g):
    o = pd.DataFrame({'requests': g.size()})
    for k in ('prompt','comp','reason','cached','cwrite','cost'):
        if c[k]: o[k] = g[c[k]].sum()
    if c['cached'] and c['prompt']: o['cache_read_ratio'] = o['cached']/o['prompt']
    if c['cost']: o['cost_share'] = o['cost']/o['cost'].sum()
    return o
print("\n== BY MODEL =="); print(summ(g).sort_values('cost' if c['cost'] else 'requests', ascending=False).to_string())
print("\n== TOTAL =="); print({k: float(df[c[k]].sum()) for k in ('prompt','comp','reason','cached','cwrite','cost') if c[k]})
if c['time']:
    print("\n== BY DAY (New York) =="); print(summ(df.groupby('_day')).to_string())
if c['prompt']:
    print("\n== PROMPT SIZE PER REQUEST ==")
    print(g[c['prompt']].describe(percentiles=[.5,.9,.99]).to_string())
    for th in (50_000,100_000,150_000):
        print(f"requests > {th:,} prompt tokens:", int((df[c['prompt']]>th).sum()), "cost share:", (df.loc[df[c['prompt']]>th, c['cost']].sum()/df[c['cost']].sum()) if c['cost'] else 'n/a')
if c['time']:
    d = df.sort_values('_t'); d['_gap'] = d['_t'].diff().dt.total_seconds()
    print("\n== CALL GAPS (s) ==", d['_gap'].describe(percentiles=[.5,.9,.99]).to_string())
    print("gaps > 300s (5-min cache TTL would expire):", int((d['_gap']>300).sum()), "of", len(d))
    d['_sess'] = (d['_gap']>1800).cumsum()
    s = d.groupby('_sess').agg(start=('_t','min'), end=('_t','max'), n=(c['model'],'size'), **({'cost':(c['cost'],'sum')} if c['cost'] else {}))
    print("\n== BURSTS (gap>30min splits) =="); print(s.to_string())
    # model sequence per burst, shows architect(opus)/tester(haiku)/coder(sonnet)/reviewer(opus) pattern
if c['cost']:
    print("\n== TOP 15 COSTLIEST REQUESTS =="); print(df.nlargest(15, c['cost'])[[x for x in (c['time'],c['model'],c['prompt'],c['cached'],c['cwrite'],c['comp'],c['cost']) if x]].to_string())
