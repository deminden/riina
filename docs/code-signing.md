# Code signing policy

Windows releases are not signed yet, so Windows can warn before opening them.
Riina plans to apply to the SignPath Foundation. Once a release is signed, this
applies: free code signing provided by [SignPath.io](https://signpath.io),
certificate by [SignPath Foundation](https://signpath.org).

## Roles

- Committers and reviewers: accounts with write access to
  [deminden/riina](https://github.com/deminden/riina).
- Approver: [deminden](https://github.com/deminden). Every signing request needs
  a manual approval.

Everyone in these roles uses multi-factor authentication on GitHub and SignPath.

## What is signed

`riina.exe`, `riina-cli.exe` and the Windows installer, all built from this
repository by the [release workflow](../.github/workflows/release.yml). The
playback engine and other bundled libraries belong to their own projects and are
not signed as Riina.

Riina's [privacy page](privacy.md) lists every connection it makes.

## Turning signing on

Signing steps are skipped until the repository has these settings:

| Kind | Name | Value |
|---|---|---|
| Variable | `SIGNPATH_ORGANIZATION_ID` | Organization ID from SignPath |
| Variable | `SIGNPATH_PROJECT_SLUG` | Project slug |
| Variable | `SIGNPATH_POLICY_SLUG` | Release signing policy slug |
| Secret | `SIGNPATH_API_TOKEN` | API token of a SignPath submitter |

SignPath needs two artifact configurations for the project. `application` signs
`riina.exe` and `riina-cli.exe` in a ZIP. `installer` signs the
`riina-<version>-windows-x86_64-setup.exe` file in a ZIP.

The workflow waits up to 30 minutes for each of the two approvals. It then
checks that every signature is valid and timestamped before it continues. The
portable archive, installer and published checksums all contain the signed
files. Run a candidate without publishing it first.
