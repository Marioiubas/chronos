# Third-party material

The current project bundles no third-party Java library, build wrapper, or test
framework. Application, tests, build utility, packaging, and vault checks use JDK
APIs only. Install a JDK separately under its vendor's terms; no runtime is bundled.

Research is linked and summarized in the vault; no external paper PDF or source
code is vendored. GitHub Actions helpers are hosted CI services and are not required
to build locally. Their upstream terms remain with their respective projects.

Older Git history contains a superseded toolchain and its notices. That history
does not describe the current JDK-only project; see
[ADR-0005](docs/05-decisions/0005-jdk-only-project.md).
