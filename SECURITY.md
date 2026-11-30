# Security

## What lxask does and does not do

- lxask **never runs the commands it suggests**. It prints them; you decide whether to
  run them. Read every command before you do, especially ones marked `warning:` or
  `unverified:`.
- Local answers need no network. By default, lxask checks GitHub for a newer release
  once a day; it does not send questions in that check. Set `LXASK_UPDATE_CHECK=off`
  to disable it. `lxask --share` prints a link; it does not submit a report.
- By default `lxask --serve` answers only your user over a private Unix socket.
  If you enable `--listen` and configure a remote client, its questions and token
  travel over unencrypted TCP. Use a trusted network or an encrypted tunnel;
  see [the server documentation](docs/usage.md).
- The base installer verifies selected release assets against `SHA256SUMS`. A binary
  explicitly supplied with `--program` is trusted separately. The optional SecAsk
  installer checks the pack's structure; that is not a cryptographic integrity check.

## Reporting a problem

If you find a security problem (for example a way for one user to talk to another
user's server, a file written where it should not be, or the installer trusting
something it should not), please report it privately through GitHub's
[security advisory form](https://github.com/arxhr007/lxask/security/advisories/new)
rather than a public issue. Say what you found, how to reproduce it, and the lxask
version (`lxask --version`). If the form is not available, open an issue that only
asks for a private way to report, without the details.

A dangerous command suggested by the model is a wrong answer rather than a security
hole in the program: report it with `lxask --bad` and `lxask --share`, or as a "Bad
answer" issue.
