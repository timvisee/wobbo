# Dates, times and repeats

Everything about time that you can type, in the name of a task or in the field at the top of the date picker. It also
works in the [API](api.md), when importing, and in templates. Capitals don't matter.

The last one counts if there are several. Click a word that lights up to turn it back into plain text. What isn't in
this list stays in the name of the task.

## Dates

| Type | Means |
| --- | --- |
| `today`, `tonight`, `this evening`, `end of day` | Today |
| `tomorrow`, `tmr`, `tomorrow morning` | Tomorrow |
| `day after tomorrow` | In two days |
| `friday`, `fri`, `this friday`, `on friday` | The first Friday after today |
| `next friday`, `friday next week`, `next week on friday` | Friday next week |
| `weekend`, `this weekend` | Saturday |
| `next weekend` | Saturday of next week |
| `next week` | Monday next week |
| `next month`, `next year` | The first day of it |
| `end of week` | Friday |
| `end of month`, `eom`, `end of next month`, `end of year` | The last day of it |
| `in 3 days`, `in a week`, `in two months`, `in a couple of days`, `in 1 year` | Counting from today |
| `5 jan`, `jan 5`, `5th of january`, `january 5th` | The first time that it's that day |
| `5 jan 2028`, `jan 5, 2028` | That day |
| `friday 5 jan`, `fri 2028-01-07` | That date, whatever day it is |
| `2028-01-05`, `5-1-2028`, `5.1.2028` | The same. The day comes first, unless the year does |
| `on the 15th`, `by the 15th` | The first 15th of a month |

You can write `on`, `by`, `due`, `from` or `starting` before a date.

## Times

| Type | Means |
| --- | --- |
| `at 9`, `9:00`, `9am`, `at 9 o'clock`, `@9:00` | 9:00 |
| `17:30`, `5:30pm`, `5:30 pm`, `at 17.30`, `at 17h30` | 17:30 |
| `at noon`, `tomorrow noon` | 12:00 |
| `tonight at 8`, `friday evening at 8` | 20:00 |
| `in 20 minutes`, `in half an hour`, `in 2 hours`, `in 3h` | Counting from now |

A time without a date is for today, or for tomorrow if it has passed. `today at 9` is 21:00 once it's past 9:00, unless
you write `9:00` or `9am`. A time has no timezone: 9:00 is 9:00 wherever
you are.

## Repeats

Start with `every` or `each`. The date moves on when you complete the task.

| Type | Means |
| --- | --- |
| `every day`, `daily`, `every morning`, `once a day` | Every day |
| `every weekday`, `every workday`, `on weekdays` | Monday to Friday |
| `every weekend` | Every Saturday |
| `every 3 days`, `every other day`, `every three weeks`, `every 2 years` | With days, weeks, months or years in between |
| `every monday`, `on mondays`, `every mon, wed and fri` | On days of the week |
| `every 2 weeks on tuesday`, `every other tuesday` | Every second Tuesday |
| `every month on the 15th`, `every 15th`, `the 15th of every month` | On a day of the month, or its last day if it's shorter |
| `every last day`, `last day of every month` | The last day of the month |
| `every first monday`, `every last friday of the month`, `every 2 months on the first monday` | On a weekday of the month |
| `every quarter` | Every three months |
| `every 15 apr`, `every april 15th`, `every year on apr 15` | Every year on that day |
| `every year`, `yearly`, `every month`, `monthly`, `every week`, `weekly` | On the same day as the first time |

`daily`, `weekly`, `monthly` and `yearly` only count after the name of the task, at the end or before something else
that you type, as in `Water plants daily at 9`. A “weekly report” stays a name.

Two of these may surprise you: `every 5th day` is the 5th of every month, unlike `every 5 days`. And
`every second friday` is every other Friday, unlike `every 2nd friday`, which is the second one of the month.

### Start and end

| Type | Means |
| --- | --- |
| `every day from 1 jun`, `every week starting tomorrow` | The first time |
| `every day until 8 oct`, `every monday ending 2028-07-01`, `every day ends 1 jul 2028` | The last day that it can be due |
| `every day at 9:00 until friday`, `every week from 1 jun until 1 sep` | All together |

Completing the last one completes the task for good. The date picker has *Until* for this too.

### Counting from when you do it

| Type | Means |
| --- | --- |
| `every! 3 days`, `every! month` | Counts from the day that you complete it, rather than the day it was due |
| `every ~2 weeks`, `about every month`, `every 2 weeks or so` | Roughly this often, see [Chores](features.md#chores) |

## Waiting

| Type | Means |
| --- | --- |
| `wait until monday`, `hide until 5 jan` | Hides the task until then, see [Waiting tasks](features.md#waiting-tasks-and-views) |

Any date from the first table works after `until`.
