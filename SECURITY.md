# Security Policy

## Reporting a Vulnerability

If you discover a security issue, integrity bypass (e.g., digest verification, held-out partition leakage, path traversal in artifact storage), or inadvertent inclusion of restricted data or credentials in Project Nullwake:

1. **Do not open a public GitHub issue** with exploit payloads or sensitive findings.
2. Report privately to **MikeWhob Labs LLC** via GitHub Private Vulnerability Reporting on `https://github.com/MikeWhobLabs/project-nullwake/security/advisories/new`.
3. Include affected crate/file paths, reproduction steps, and expected vs. observed behavior.

## Supported Scope

Security and integrity reports cover the latest tagged public release (`v0.1.0`) and `main` branch of `nullwake-research`, `nullwake-sim`, `nullwake-voynich`, and the `nullwake` CLI.

Note: Optional live LLM inference (`--features live-inference`) reads API keys exclusively via environment variable references (`api_key_env`); never store raw credentials inside experiment TOML or JSON files.
