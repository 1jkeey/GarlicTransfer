# GarlicTransfer for iOS

GarlicTransfer for iPhone and iPad is a native SwiftUI client for PS5 Data Transfer and authorized GarlicSaves processing. This source snapshot follows [the initial upstream iOS contribution](https://github.com/earthonion/GarlicTransfer/pull/70) and was synchronized with the standalone port (v0.4.24 build 529, source `d973873`). Its author continues the standalone app in [jxzvyy/GarlicTransfer-iOS](https://github.com/jxzvyy/GarlicTransfer-iOS); this folder is the version built with GarlicTransfer.

- **Requirements.** iOS or iPadOS 17 or later, Local Network access, and a compatible PS5 on the same network. Hosted processing or key derivation requires an authorized GarlicSaves installation.
- **Save workflows.** Pair and download original saves, use eligible hosted batches for decrypt, encrypt and resign, and review title and account before restoring. Keep independent backups and verify results in the game. Upload can overwrite console data.
- **Experiments.** The personal local helper, local Oracle, Volunteer Worker and ReRegion have separate requirements. A successful build does not establish support for a console firmware, game or signer. See the [developer guide](DEVELOPER_GUIDE.md) for the applicable experimental limits.
- **Distribution.** The [release workflow](../.github/workflows/build.yml) attaches the unsigned IPA built by the [iOS workflow](../.github/workflows/ios.yml) to every [GarlicTransfer release](https://github.com/earthonion/GarlicTransfer/releases); the standalone app has its own releases. The iOS project retains the existing `dev.garlictransfer.ios` bundle identifier. An independently distributed fork should choose its own identity and update trust configuration.

For source layout, build instructions, safety invariants and test coverage, see the [developer guide](DEVELOPER_GUIDE.md). For data handling and security reporting, see [privacy](PRIVACY.md), [terms](TERMS.md) and [security](SECURITY.md).

GarlicTransfer is developed by earthonion and contributors. The iOS implementation was contributed by [@jxzvyy](https://github.com/jxzvyy) (formerly jxz4y). The app, bundled data and helper preserve their original license notices. See [GPL-3.0](LICENSE) and [third-party notices](THIRD_PARTY_NOTICES.md).
