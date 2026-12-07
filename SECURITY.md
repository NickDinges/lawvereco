# Security policy

## Supported versions

Only the latest released version receives fixes.

## Reporting a vulnerability

Please **do not** open a public issue for security problems. Use GitHub's
[private vulnerability reporting](https://docs.github.com/en/code-security/security-advisories/guidance-on-reporting-and-writing-information-about-vulnerabilities/privately-reporting-a-security-vulnerability)
("Report a vulnerability" on the repository's *Security* tab). You will get an answer as
soon as possible; please allow time for a fix before any public disclosure.

lawvereco has no runtime dependencies and performs no I/O beyond what the calling program
does. The most likely issues are denial of service through very large inputs; the planner
offers `solve_with_budget` and the Pareto search `max_per_node` to bound the work.
