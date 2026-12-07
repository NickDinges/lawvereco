# lawvereco for PHP

*Lawvere & Co.* – minimal category theory, a multi-criteria Pareto solver and a capacity planner for distributed manufacturing. This is the PHP implementation; the same library exists, with identical behaviour and output, in Rust, Go, C#, Python and PHP.

## Install

```sh
composer require nickdinges/lawvereco
```

```php
use Lawvereco\{Category, Kpi, NetworkBuilder, Planner, Solve};
```

## Try it

```sh
php examples/bike.php
```

## Documentation

- [Project README](https://github.com/NickDinges/lawvereco#readme)
- [Introduction for beginners](https://github.com/NickDinges/lawvereco/blob/main/docs/INTRODUCTION.md) (German: [EINFUEHRUNG.md](https://github.com/NickDinges/lawvereco/blob/main/docs/EINFUEHRUNG.md))
- [The mathematics behind it](https://github.com/NickDinges/lawvereco/blob/main/docs/THEORY.md)

Copyright (c) 2026 Nick Dinges. Licensed under the [Mozilla Public License 2.0](https://mozilla.org/MPL/2.0/).
