# Changelog

All notable changes to voicegate are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses
[Semantic Versioning](https://semver.org/spec/v2.0.0.html). Before 1.0, minor
versions may contain breaking changes.

## [Unreleased]

### Added

- Synthetic call transcript examples with per-record labels and a deterministic Python exporter for RegLLM (#35).

- `GET /jobs/{id}/transcript` accepts optional `from` and `to` times in seconds.
  JSON and plain text include a source reference to the full stored transcript.
- tinyasr is the default ASR engine: CPU-only INT4 models, 75 languages, tinylid
  language detection. Whisper moves behind the `voicegate-worker` cargo feature
  `whisper`. Config: `[asr] engine`, `[asr.tinyasr]`, `VOICEGATE_ASR_ENGINE`,
  `VOICEGATE_TINYASR_MODEL_DIR`, `VOICEGATE_TINYASR_LANGUAGES`. See `docs/asr-engines.md`.
- `scripts/fetch-models.sh` and `models/manifest.toml`: model downloads pinned to a
  Hugging Face commit and checked against recorded sha256 values.
- Transcripts record `metadata.asr` (engine, model id, revision, model sha256).
- One-command local stack: `docker compose --env-file .env -f docker/docker-compose.yml up --build -d`
  starts api, control, worker, Redis and S3-compatible storage on CPU, with a
  one-shot `models` service that fetches the tinyasr models and a `dev-seed`
  service that creates a local API key.
- Kubernetes manifests for the control plane, a model-fetch initContainer for
  workers, a non-root security context on every pod, and a `kustomization.yaml`.
- Deployment guides: `docs/deployment/local.md`, `kubernetes.md` and `clouds.md`.
- CI workflow: fmt, clippy, build, test, cargo-audit, a compose config check and
  a local `docker build` of each image.
- Community files for the public repository: `CONTRIBUTING.md`,
  `CODE_OF_CONDUCT.md`, `SECURITY.md`, `AGENTS.md`, `ROADMAP.md`, issue
  templates and a pull request template.

### Changed

- README: each integration row links to its tracking issues here and in the other repo.

- Docs, SDK metadata and crate descriptions describe voicegate as software that
  runs inside the firm's own tenancy. Commercial content and competitive targets
  were removed from `docs/architecture.md`, and internal notes from
  `docs/PLAN.md`. The Rev.ai job API shape is stated as a
  compatibility property, not as a replacement claim.
- Dockerfiles: multi-stage builds, slim Debian runtime, UID 10001, CPU by
  default; the worker takes `WORKER_FEATURES` and `RUNTIME_IMAGE` build args for
  the optional Whisper and GPU image.
- Licence changed from MIT to Apache-2.0.
- Local object storage moved from MinIO to the Versity S3 Gateway, because MinIO
  no longer publishes community container images.

### Fixed

- CI is green: clippy passes with `-D warnings` across the workspace, the
  `test_detect_mp3_id3` fixture is a realistic length, and `cargo audit` passes
  after a lockfile update and `rusqlite` 0.32 -> 0.44 (bundled SQLite)
  (#1, #2, #3, #4, #42).
- The api and worker read `VOICEGATE_REDIS_URL`, `VOICEGATE_S3_*`, `VOICEGATE_HOST`
  and `VOICEGATE_PORT` from the environment; before, they always used built-in
  defaults and could not reach Redis in a container.
- API routes use the `{id}` path syntax that axum 0.8 requires; the api no
  longer panics at startup.
- The worker image ships `models/manifest.toml` next to `fetch-models.sh`.
- `docs/sdk/python.md` examples use the names and options the Python SDK
  provides: `submit_job_url` / `submit_job_file` keyword arguments,
  `get_transcript_srt` / `get_transcript_vtt`, the real streaming client and
  error fields. Before, the page imported `JobOptions` and called
  `get_captions`, which do not exist (#9).

### Removed

- Per-minute price tables in the control plane. Usage time is still metered
  per tenant; the recorded cost is zero.

- The release workflow that pushed images to GHCR and created GitHub releases.
