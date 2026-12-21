<picture>
	<source media="(prefers-color-scheme: light)" srcset=".github/assets/monorepo_cover_light.png">
	<img alt="Modrinth Monorepo Cover" src=".github/assets/monorepo_cover.png">
</picture>

![Issues](https://img.shields.io/github/issues-raw/Modrinth/code?color=c78aff&label=issues&style=for-the-badge)
![Pull Requests](https://img.shields.io/github/issues-pr-raw/Modrinth/code?color=c78aff&label=PRs&style=for-the-badge)
![Contributors](https://img.shields.io/github/contributors/Modrinth/code?color=c78aff&label=contributors&style=for-the-badge)
![Lines of Code](https://img.shields.io/endpoint?url=https://loctopus.creeperkatze.dev/github/modrinth/code/badge?style=flat&logoColor=white&color=c78aff&style=for-the-badge)
![Commit Activity](https://img.shields.io/github/commit-activity/m/Modrinth/code?color=c78aff&label=commits&style=for-the-badge)
![Last Commit](https://img.shields.io/github/last-commit/Modrinth/code?color=c78aff&label=last%20commit&style=for-the-badge)

## Kumo app

**Kumo app** is a Minecraft launcher for Windows, macOS and Linux, built on top of **Modrinth App** (GNU GPL-3.0). It adds its own features on top of that base, including a Productivity tab, a built-in Minecraft Rust mode that downloads and launches the native Rust client without Java, Horizon modpack import, automatic description translation, friend chat and co-op invites, and internet tunneling for local worlds via `bore.pub`.

Kumo app incorporates code and ideas from several open-source projects. All upstream sources and their licenses are listed in [NOTICE.md](NOTICE.md):

- **Modrinth App** — the base launcher core (GNU GPL-3.0).
- **Millida Launcher (Мілліда Лаунчер)** — ported authored modules for friend chat, co-op invites, and user features.
- **Horizon** — ideas and support/import code for Horizon modpacks, used under its open-source license.
- **bore (`bore-cli`)** — built-in network tunneling for local worlds (MIT license).

The launcher itself is licensed under the **GNU General Public License v3.0** — see [LICENSE](LICENSE).

## Modrinth Monorepo

Welcome to the Modrinth Monorepo, the primary codebase for the Modrinth website, app, API and documentation. It contains ![Lines of code](https://img.shields.io/endpoint?url=https://loctopus.creeperkatze.dev/github/modrinth/code/badge%3Fformat%3Dhuman&logoColor=white&color=black&label=) lines of code and has ![Contributors](https://img.shields.io/github/contributors/Modrinth/code?color=black&label=) contributors!

If you're not a developer and you've stumbled upon this repository, you can access the web interface on the [Modrinth website](https://modrinth.com) and download the latest release of the app [here](https://modrinth.com/app).

## Development

This repository contains several projects. For detailed development information, please refer to their respective guides:

| Project       | Directory              | Guide                                                     |
| ------------- | ---------------------- | --------------------------------------------------------- |
| Website       | `apps/frontend`        | [Guide](https://docs.modrinth.com/contributing/knossos/)  |
| App           | `apps/app`             | [Guide](https://docs.modrinth.com/contributing/theseus/)  |
| API           | `apps/labrinth`        | [Guide](https://docs.modrinth.com/contributing/labrinth/) |
| Documentation | `apps/docs`            | [Guide](https://docs.modrinth.com/contributing/docs/)     |

Shared libraries live in `packages/`.

## Contributing

We welcome contributions! Before submitting any contributions, please read our [contributing guidelines](https://docs.modrinth.com/contributing/getting-started/).

If you plan to fork this repository for your own purposes, please review our [copying guidelines](COPYING.md).

## Sponsors

[![CI powered by Namespace](https://namespace.so/oss/badge.svg)](https://namespace.so/github-actions/?utm_source=oss&utm_campaign=modrinth)
[![FOSSA Status](https://app.fossa.com/api/projects/git%2Bgithub.com%2Fdakostiv-ux%2Fkumo-app.svg?type=shield)](https://app.fossa.com/projects/git%2Bgithub.com%2Fdakostiv-ux%2Fkumo-app?ref=badge_shield)

Thanks to [Namespace](https://namespace.so/github-actions/?utm_source=oss&utm_campaign=modrinth) for sponsoring Modrinth's CI.

## Security

If you discover a security vulnerability within our codebase, please follow our [responsible disclosure guidelines](https://modrinth.com/legal/security).

## Support

If you need help with the Modrinth web interface or app, please visit our [support page](https://support.modrinth.com). For general inquiries, you can also join our [Discord server](https://discord.modrinth.com).

## License

Kumo app is licensed under the GNU GPL-3.0 (see [LICENSE](LICENSE)). All packages in this repository are licensed under their respective licenses — see the [copying guidelines](COPYING.md) and the full attribution list in [NOTICE.md](NOTICE.md), including the Modrinth App (GPL-3.0), Millida Launcher, Horizon, and bore (MIT) components.


[![FOSSA Status](https://app.fossa.com/api/projects/git%2Bgithub.com%2Fdakostiv-ux%2Fkumo-app.svg?type=large)](https://app.fossa.com/projects/git%2Bgithub.com%2Fdakostiv-ux%2Fkumo-app?ref=badge_large)