# till
tired of "ai slop" money trackers?
introducing till: a fast, no-nonsense money tracker for your terminal.

## table of contents
- [requirements](#requirements)
- [installation](#installation)
- [features](#features)
  - [core ledger](#core-ledger) (`bal`, `add`, `sc`, `ls`, `grep`, `edit`, `rm`, `undo`)
  - [analytics](#analytics) (`top`, `diff`, `spark`, `why`)
  - [planning](#planning) (`every`, `goal`, `afford`, `runway`, `forecast`)
  - [storage](#storage)
- [contributions](#contributions)
- [bugs](#bugs)
- [license](#license)

## requirements
- a working computer should be good (atp, i might add bitcoin miner later on). linux is optional.
- [rust](https://rust-lang.org/tools/install/) installed.

## installation
for now, clone this repository:
```shell
$ git clone https://www.github.com/itzfelixv/till
$ cd till
```

then build for your own os and architecture:
```shell
$ cargo build --release
```

## features

### core ledger

#### bal
> query for current balance.
```shell
$ till bal
$800.01
```

#### add
> add a record. can specify a custom currency (`--cur`) and till will automatically convert into your currency via [frankfurter](https://frankfurter.dev/). supports inline `#category` shorthand, `-c`, `-d`, and `--rate`.
```shell
$ till add -199.99 "claude subscription" "#software"
Added #1: 2026-12-09 -$199.99 [software] claude subscription

$ till add -5000 "ramen" --cur jpy -c food
Added #2: 2026-12-09 -$31.13 (-¥5,000) [food] ramen
```

#### sc
> set your preferred currency and convert existing records atomically. see [your currency unit](CURRENCY_UNIT.md) here.
```shell
$ till sc jpy
Switched currency USD -> JPY (updated 2 transactions, 0 goals).
```

#### ls & grep
> list recent records (`-n`, `--all`, `-c`) or search by note/category with a matching subtotal.
```shell
$ till ls
#2  2026-12-09   -$31.13  [food]      ramen (-¥5,000)
#1  2026-12-09  -$199.99  [software]  claude subscription

$ till grep ramen
#2  2026-12-09  -$31.13  [food]  ramen (-¥5,000)
--- 1 match(es), total: -$31.13
```

#### edit, rm & undo
> fix mistakes without stress. `rm` soft-deletes, and `undo` automatically reverts your last `rm` or `add`.
```shell
$ till edit 1 -n "claude max"
Updated #1: 2026-12-09 -$199.99 claude max

$ till rm 2
Deleted #2: 2026-12-09 -$31.13 ramen (run `till undo` to restore)

$ till undo
Restored #2: 2026-12-09 -$31.13 ramen
```

---

### analytics

#### top
> see where your money goes (`today`, `week`, `month`, `year`, `30d`, or `YYYY-MM`).
```shell
$ till top
Top spending (2026-12-01..2026-12-09) — total: $400.00
  software       $200.00   50.0%  (1 tx)  ████████████████
  food           $150.00   37.5%  (1 tx)  ████████████
  uncategorized   $50.00   12.5%  (1 tx)  ████
```

#### diff
> compare spending, income, and net against the previous period (apples-to-apples).
```shell
$ till diff
Diff: 2026-12-01..2026-12-09 vs 2026-11-01..2026-11-09
  Spent:  $400.00 vs $100.00 (+$300.00, +300.0%)
  Income: $1,200.00 vs $1,000.00 (+$200.00, +20.0%)
  Net:    $800.00 vs $900.00 (-$100.00)
```

#### spark
> render a daily spending sparkline (default `30d`), or pass `--balance` for running end-of-day balance.
```shell
$ till spark 7d
Daily spending (2026-12-03..2026-12-09, 7d):
  ▁▁█▁▁▁▃
  total: $200.00  avg/day: $28.57  min: $0.00  max: $150.00
```

#### why
> quick breakdown of what moved your spending: period delta, biggest category movers, and largest expenses.
```shell
$ till why
Why (2026-12-01..2026-12-09 vs 2026-11-01..2026-11-09):
  Spent:  $400.00 (+$300.00, +300.0% vs prior)
  Income: $1,200.00  Net: $800.00
```

---

### planning

#### every
> recurring bills and income (`daily`, `weekly`, `biweekly`, `monthly`, `quarterly`, `yearly`, or `<N>d/w/m/y`). no background daemon, due items auto-post lazily the next time you run `till`.
```shell
$ till every add monthly -450 "rent" --start 2026-12-15
Added recurring #1: monthly -$450.00 (2026-12-15) rent

$ till every ls
#1  monthly          -$450.00  next: 2026-12-15  rent
```

#### goal
> track independent savings progress (`add`, `fund`, `ls`, `rm`) without messing up your ledger balance or spending stats.
```shell
$ till goal add laptop 1000 --by 2027-01-08
Created goal 'laptop': target $1,000.00 (by 2027-01-08)

$ till goal fund laptop 400
Goal 'laptop': $400.00 / $1,000.00 (40.0%)

$ till goal ls
  laptop  █████░░░░░░░  40.0%  $400.00 / $1,000.00  (by 2027-01-08, 30d left, $20.00/day)
```

#### afford
> check if you actually have enough money for a purchase - factoring in upcoming `every` bills and runway impact.
```shell
$ till afford 300
Afford $300.00? Caution (upcoming bills would push balance negative)
  Balance now: $500.00  ->  after purchase: $200.00
  Next 30d bills: $450.00  |  Lowest projected: -$250.00 (on 2026-12-15)
  Runway: 6 days (until 2026-12-15)  ->  6 days (until 2026-12-15)
```

#### runway & forecast
> see how long your current balance will last (`runway`) or project your future balance with a sparkline (`forecast`).
```shell
$ till runway
Runway: 6 days (until 2026-12-15)
  Current balance:   $500.00
  Avg variable burn: $10.00/day (30d window)
  Active recurring:  1 rule(s)

$ till forecast 10d
Forecast (2026-12-09..2026-12-19, 10d, recurring + variable burn):
  ██▇▇▇▁▁▁▁▁
  Start: $500.00  ->  End: -$50.00
  Lowest: -$50.00 (on 2026-12-19)
  Recurring net: -$450.00 (1 scheduled)  |  Est. variable spend: $100.00
```

---

### storage
everything lives in a single sqlite database in your os data directory (`%APPDATA%\till\till.db`, `~/.local/share/till/till.db`, or `~/Library/Application Support/till/till.db`). override it anytime with `--db <path>` or the `TILL_DB` environment variable.

## contributions
contributions are welcome. make sure to follow github's guidelines and our format.
we don't accept prs that written from ai slops. you may use ai/agents to code, but you have to write the pr yourself. otherwise, the pr will be rejected. no exceptions.
same rules apply to bugs.

## bugs
found a bug? create an issue.

## license
dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
