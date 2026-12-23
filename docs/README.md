# Documentation

Riina targets IINA v1.5.0. Windows 11 x64 is supported. The macOS and Linux
application ports are in development.

## Start here

| I want to... | Read |
|---|---|
| Install the current Windows release | [Riina 0.7.0](release-notes/0.7.0.md) |
| Build and run from source | [Development](development.md) |
| See what Riina sends, or how releases are signed | [Privacy](privacy.md) · [Code signing](code-signing.md) |
| Check platform support, verified workflows and open work | [Current status](status.md) |
| Choose the next implementation task | [Implementation plan](implementation-plan.md) |
| Understand the acceptance requirements | [Product contract](product-spec.md) |
| Run grouped checks | [Check selection](development.md#checks) |
| Run desktop checks or look up acceptance evidence by feature | [Verification](verification.md) |

## Feature and interface parity

- Find individual requirements, implementation, tests and remaining differences in the
  [requirement inventory](parity.csv).
- Choose surfaces and states from the [interface checklist](interface-parity-plan.md)
  and look up geometry in the [visual specification](visual-spec.md).
- Find captured states in the [reference audit](visual-reference-audit.md) and
  [manual capture index](macos-manual-reference-index.md). Use the
  [capture procedure](reference-capture.md) to reproduce them.
- Look up pinned source and defaults in the [upstream source map](upstream-audit.md).
- Check [platform differences](platform-differences.md) and
  [plugin compatibility](plugin-compatibility.csv) for known gaps.

## Architecture and ports

See [Architecture](architecture.md) for subsystem ownership and
[Port development](port-development.md) for setup and support gates.

| Decision | Role |
|---|---|
| [ADR 0002](adr/0002-native-d3d11-experiment.md) | Default Windows D3D11 presentation |
| [ADR 0003](adr/0003-native-presentation-boundary.md) | Surface ownership, shutdown and Windows composition |
| [ADR 0004](adr/0004-shared-gl-application-ports.md) | Shared GL application ports |
| [ADR 0005](adr/0005-macos-picture-in-picture.md) | macOS Picture in Picture boundary |

## Distribution

- [Licensing](licensing.md) and [source access](SOURCE-ACCESS.md).
- [Native distribution audit](native-distribution-audit.json) and
  [clipboard dependency audit](clipboard-dependencies.json).
- [Current Windows release notes](release-notes/0.7.0.md).
- [Brand guide](../assets/branding/BRAND_GUIDE.md),
  [asset provenance](../assets/provenance.json) and
  [third-party notices](../THIRD_PARTY_NOTICES.md).

## Keeping these docs useful

Update the page that owns the information. Keep the README, status and plan
focused on current use and outstanding work. In
[Verification](verification.md#evidence-index), retain the scoped results still
used by the status, procedures and parity inventories. Record the tested
revision, environment, artifact identity and scope when updating those results.
Run `python scripts/check-parity.py --visual-only` after changing evidence links.
