# ⚙️ MindSet OS — Complete Technical Architecture & Systems Engineering Reference

> **Snapshot Reference:** Commit `15bcd39` (`2026-11-26`) | 42 Commits | 294 Tracked Files | 200 Rust Modules (`71,453` LOC) | 568 Automated Tests  
> **Primary Stack:** 100% Pure Rust (`iced 0.14.0` + `wgpu`) · `rusqlite` WAL + HLC Oplog · `tokio` · `rodio` · Debian 13 *"Trixie"* (`live-build` + `greetd` + `labwc` Wayland) · `xorriso` Hybrid UEFI/BIOS Live ISO  
> **Organization:** L.K.S (LKS PVT LTD)

---

## Table of Contents

1. [Executive Telemetry & Design Constraints](#1-executive-telemetry--design-constraints)
2. [From Scratch to `HEAD`: The Three Architectural Generations (42 Commits)](#2-from-scratch-to-head-the-three-architectural-generations-42-commits)
3. [Cargo Workspace Topology & Dependency Architecture](#3-cargo-workspace-topology--dependency-architecture)
4. [Presentation Shell, Compositing Layers & Motion Physics (`bins/mindset-os`, `mindset-motion`)](#4-presentation-shell-compositing-layers--motion-physics)
5. [Spatial Hybrid Material System & Optical Math (`theme/*`)](#5-spatial-hybrid-material-system--optical-math)
6. [Pure-Rust Domain Core & Gamification Engines (`crates/mindset-core`)](#6-pure-rust-domain-core--gamification-engines)
7. [Exam Intelligence, Rubric Grading & Competitive MCQ Engines (`mindset-core::agent`)](#7-exam-intelligence-rubric-grading--competitive-mcq-engines)
8. [OS Kernel Substrate, Process Limits, Auth, Updates & Recovery (`crates/mindset-sys`)](#8-os-kernel-substrate-process-limits-auth-updates--recovery)
9. [Dual-Database SQLite Architecture, WAL Pragmas & HLC Sync (`storage/db.rs`, `mindset-sys/src/db`)](#9-dual-database-sqlite-architecture-wal-pragmas--hlc-sync)
10. [Pure-Rust Document Engine & Vault Security (`fs/document.rs`, `fs/explorer.rs`)](#10-pure-rust-document-engine--vault-security)
11. [Maindy AI: Hybrid Routing, RAG Vault, `<os_action>` Security & Bilingual TTS (`mindset-intelligence`, `ai/*`)](#11-maindy-ai-hybrid-routing-rag-vault-os_action-security--bilingual-tts)
12. [Focus Integrity Daemon, Chromium MV3 Bridge & Network Doctor (`mindset-net`, `mindset-focus-guard`)](#12-focus-integrity-daemon-chromium-mv3-bridge--network-doctor)
13. [MindStore `.ms` Packaging & MindSet Connect Protocol (`ms_package.rs`, `connect-protocol`)](#13-mindstore-ms-packaging--mindset-connect-protocol)
14. [Bootable Debian 13 ("Trixie") Wayland Live ISO Pipeline & CI/CD Engineering (`iso-builder/`, `.github/workflows/`)](#14-bootable-debian-13-trixie-wayland-live-iso-pipeline--cicd-engineering)
15. [Verification Infrastructure: Custom Inspectors, MCP Servers & 4-Tier E2E Suite](#15-verification-infrastructure-custom-inspectors-mcp-servers--4-tier-e2e-suite)

---

## 1. Executive Telemetry & Design Constraints

MindSet OS is engineered around strict resource ceilings so that a complete visual desktop shell, PDF/PPTX engine, local RAG retriever, audio synthesizer, and background focus daemon run smoothly on modest 4–8 GB RAM student machines and virtualized VMs without sluggishness:

| Engineering Axis | Measured / Enforced Specification | Source / Enforcement Mechanism |
| :--- | :--- | :--- |
| **Codebase Scale (`15bcd39`)** | **294** tracked files, **200** `.rs` files, **71,453** Rust LOC | `git ls-files` & recursive workspace LOC count (`crates/`, `bins/`, `services/`, `tests/`) |
| **Automated Test Coverage** | **568** total tests (**266** 4-tier E2E + **302** crate/bin unit tests) | [tests/e2e_suite.rs](file:///C:/MINDSETOS/tests/e2e_suite.rs) + inline `#[test]` / `#[tokio::test]` |
| **Release Binary Profile** | `opt-level = "s"`, `lto = "thin"`, `codegen-units = 1`, `panic = "abort"`, `strip = true` | [Cargo.toml](file:///C:/MINDSETOS/Cargo.toml) |
| **Shell Resident Memory Target** | **< 120 MB RSS** watchdog (`60–80 MB` idle goal; `< 150 MB` meter ceiling) | `MemoryWatchdogService` ([crates/mindset-sys](file:///C:/MINDSETOS/crates/mindset-sys/src/kernel/registry.rs)), [bins/mindset-os/src/bin/mindset-shell.rs](file:///C:/MINDSETOS/bins/mindset-os/src/bin/mindset-shell.rs) |
| **Idle CPU Usage** | **0% idle GPU/UI redraws** — frame subscription tears down when springs settle (`< 0.0005`) | [bins/mindset-os/src/lib.rs](file:///C:/MINDSETOS/bins/mindset-os/src/lib.rs#L4795-L4832), [crates/mindset-motion/src/lib.rs](file:///C:/MINDSETOS/crates/mindset-motion/src/lib.rs) |
| **Surface Shader Budget** | **<= 256 KB** (`262,144` bytes) analytical 2D SDF vs **16.59 MB** multi-pass 1080p blur (**63.28x** reduction) | [bins/mindset-os/src/theme/liquidmorphism.rs](file:///C:/MINDSETOS/bins/mindset-os/src/theme/liquidmorphism.rs#L35-L94) |
| **Ollama Low-RAM Guard** | Refuses local LLM spin-up below **3584 MB** total RAM; posts `"keep_alive": 0` for instant eviction | [bins/mindset-os/src/ai/engine.rs](file:///C:/MINDSETOS/bins/mindset-os/src/ai/engine.rs#L41-L126) |
| **Bootable Live ISO Budget** | **< 2.5 GB** hybrid BIOS/UEFI Debian 13 *"Trixie"* `amd64` Live Image | [.github/workflows/build-iso.yml](file:///C:/MINDSETOS/.github/workflows/build-iso.yml) |

---

## 2. From Scratch to `HEAD`: The Three Architectural Generations (42 Commits)

Examining the full 42-commit Git history (`2026-11-11` to `2026-11-26`) reveals how MindSet OS evolved across **three distinct rendering and packaging generations** while keeping its Rust kernel, domain math, and database foundations continuously hardened:

```mermaid
flowchart LR
    Gen1["Generation 1: Commits 1-30\n(Nov 11-12, 2026)\nTauri 2 + React/TS + pnpm\n+ Rust Kernel / SQLite / Connect"] --> Gen2["Generation 2: Commits 31-32\n(Nov 21-23, 2026)\nCustom wgpu Engine Archive\n(taffy, cosmic-text, WGSL) +\nMigration to Iced 0.14.0"]
    Gen2 --> Gen3["Generation 3: Commits 33-42\n(Nov 23-26, 2026)\nPure-Rust Iced 0.14.0 Shell\nWeb Bloat Purged (-62k LOC in 319923b)\nDebian 13 Wayland (greetd + labwc) + .ms"]
```

### Generation 1 — Polyglot Monorepo (`b28cb41` .. `9a67297`)
- Bootstrapped as a **Tauri 2 + React/TypeScript + pnpm** desktop shell paired with a native mobile companion (`apps/mindset-desktop`, `apps/mindset-mobile`, `packages/*`) backed by modular Rust subsystems (`crates/mindset-sys` kernel, SQLite dual-DB WAL, HLC sync oplog, biometric auth, `cgroups v2` monitor, atomic `ostree` updater, hardware/Bluetooth/Wi-Fi device controllers, and `connect-protocol`).
- *(Historical documentation artifact note: [CONTRIBUTING.md](file:///C:/MINDSETOS/CONTRIBUTING.md) still reflects Generation 1 commands (`pnpm`), though all web/Tauri assets were later removed.)*

### Generation 2 — Pure-Rust Native Engine Transition (`f32ec14`, `57b2555`)
- Eliminated Chromium/WebView runtime RAM overhead by building custom native `wgpu` rendering experiments (archived under `archive/mindset-render-wgpu-v1/` with `mindset-render`, `mindset-surface`, `mindset-ui`, `mindset-material`, `taffy` flex layout, `cosmic-text`, and custom WGSL shaders `liquid_glass.wgsl` and `kawase_blur.wgsl`), documented conceptually in [docs/UI_ARCHITECTURE_V3.md](file:///C:/MINDSETOS/docs/UI_ARCHITECTURE_V3.md).
- Converged onto **Iced `0.14.0` (`wgpu` + `tiny-skia` + Elm architecture)** inside [bins/mindset-os](file:///C:/MINDSETOS/bins/mindset-os), preserving the mathematical UI design rules (analytical SDFs, spring animations, WCAG AAA scrims) with upstream Iced stability.
- Introduced `mindset-core`, `mindset-intelligence`, `mindset-net`, `mindset-motion`, `whole_inspector_plugin`, custom design/engagement MCP servers, and initial `iso-builder`.

### Generation 3 — Pure-Rust Wayland OS & Production Hardening (`f30fc35` .. `15bcd39`)
- **Commit `319923b` (Nov 25):** Purged 700 legacy Tauri/React/`archive/` files (-62k lines) and upgraded the live Linux session from legacy X11/Openbox to **Wayland (`greetd` + `labwc`)** running `mindset-shell` directly.
- **Commits `f66d2ad` .. `db42170`:** Resolved Linux cross-compilation `cfg` type mismatches (`cgroups_limiter`, network state), hardened `live-build` (`noauto`, `--linux-flavours amd64`, `--security false`, canonical Debian mirrors, root-owned chroot CI cache handling), and built the 4-tier E2E test suite plus pure-Rust PDF/PPTX parsing.
- **Commits `3025c9c` .. `15bcd39` (`HEAD`, Nov 26):** Removed external FreeTube dependencies (`WHOLE_INSPECTOR_REPORT.md` reflects pre-`15bcd39` notes), shipped native **YouTube Study**, **MindStore (`.ms` ecosystem)**, weekend/energy-adaptive capsule scheduling, L.K.S GRUB/boot branding, and QEMU KVM-to-TCG CI smoke testing.

---

## 3. Cargo Workspace Topology & Dependency Architecture

The workspace in [Cargo.toml](file:///C:/MINDSETOS/Cargo.toml) declares **11 workspace members** cleanly separated into UI-agnostic domain logic, OS substrate, AI intelligence, network protection, physics motion, focus daemon, workspace diagnostic CLI/library (`whole_inspector_plugin`), and headless tests:

```mermaid
flowchart TB
    subgraph Binaries["User-Space Binaries & Daemon"]
        Shell["bins/mindset-os\n(mindset-os & mindset-shell)\nIced 0.14.0 + wgpu"]
        Daemon["services/mindset-focus-guard\nBackground Process Watcher (3s poll)"]
        Inspector["crates/whole_inspector_plugin\nStandalone Audit CLI & Lib"]
    end

    subgraph CoreLibs["Pure-Rust Workspace Libraries"]
        Core["crates/mindset-core\nDomain State, Planner, Boss, Exam Scout"]
        Sys["crates/mindset-sys\nKernel, SQLite HLC, Auth, cgroups, .ms, FS"]
        Intel["crates/mindset-intelligence\nRouter, RAG Vault, PromptGuard, Tools"]
        Net["crates/mindset-net\nMV3 Bridge, Shorts/OTT Shield, NetDoctor"]
        Motion["crates/mindset-motion\n1/240s Semi-Implicit Euler Springs"]
        Policy["crates/mindset-focus-policy\nApp Process & Schedule Rules"]
        Proto["crates/mindset-connect-protocol\n(crate: connect-protocol)\nFrame Wire, QR Pair, Sync"]
    end

    E2E["tests/ (e2e_suite)\nHeadlessHarness 4-Tier Suite"] --> Shell
    Shell --> Core & Sys & Intel & Net & Motion
    Sys --> Proto & Net
    Daemon --> Policy
    E2E --> Core & Sys & Intel & Net & Motion
```

### Shared Workspace Crates & System Dependencies
- **GUI & Graphics:** `iced = "0.14.0"` with `features = ["wgpu", "tokio", "image", "canvas", "advanced"]` ([bins/mindset-os/Cargo.toml](file:///C:/MINDSETOS/bins/mindset-os/Cargo.toml)).
- **Concurrency & HTTP:** `tokio = "1"` (`full`), `reqwest = "0.12"` (`rustls-tls`, `json`, `stream` — pure-Rust TLS eliminating OpenSSL dynamic linking failures inside live ISOs), `futures-util`.
- **Storage & Archives:** `rusqlite = "0.32"` (`bundled` static SQLite compilation), `zip`, `flate2`, `quick-xml`.
- **Security & Identity:** `sha2`, `bcrypt`, `ed25519-dalek` / fingerprint verification, `chrono`, `uuid`.
- **OS & Multimedia:** `sysinfo = "0.33"`, `rodio = "0.19"`, `rfd = "0.15"`, `dirs`, `tracing`.

---

## 4. Presentation Shell, Compositing Layers & Motion Physics

### Dual Entrypoints & CLI Launch Discipline
Both [bins/mindset-os/src/main.rs](file:///C:/MINDSETOS/bins/mindset-os/src/main.rs) (`mindset-os`) and [bins/mindset-os/src/bin/mindset-shell.rs](file:///C:/MINDSETOS/bins/mindset-os/src/bin/mindset-shell.rs) (`mindset-shell`) configure borderless compositing (`decorations: false`), set Linux Wayland `application_id = "mindset-shell"`, compile-time embed Indic + Latin fonts via `include_bytes!`:
- `assets/fonts/NotoSans-Regular.ttf`
- `assets/fonts/NotoSansTamil-Regular.ttf`
- `assets/fonts/NotoSansMalayalam-Regular.ttf`

Startup flags parsed by [`LaunchOptions::parse_args`](file:///C:/MINDSETOS/bins/mindset-os/src/lib.rs#L60-L120) support `--windowed`, `--fullscreen`, `--skip-boot`, `--size <WxH>`, `--theme <alpine|dark|violet|amber>`, `--wallpaper <path>`, and `--smoke-frames <N>` (for automated CI frame-render smoke checks).

### Elm Architecture & Z-Stack Compositing Order
In [`MindSetApp::view`](file:///C:/MINDSETOS/bins/mindset-os/src/lib.rs#L4479-L4789), visual layers are composited deterministically:
1. **Boot Splash Gate:** [`BootSplashProgram`](file:///C:/MINDSETOS/bins/mindset-os/src/shell/boot_splash.rs#L81) renders liquidmorphic auroras + `"HELLO ACHIEVER"` for `BOOT_DURATION_SECS = 2.8` seconds, then permanently detaches.
2. **OOBE Gate:** 3-step [`OnboardingData`](file:///C:/MINDSETOS/bins/mindset-os/src/onboarding/mod.rs#L24) wizard until `user_profile.onboarding_completed == 1`.
3. **Wallpaper & Base Desktop:** [`ProceduralCosmicWallpaper`](file:///C:/MINDSETOS/bins/mindset-os/src/shell/wallpaper.rs#L93) or box-downsampled user wallpaper (`downsample_rgba_box` caps 4K/8K textures to `<= 1080p` memory budgets), topped by HUD cards (`Briefing`, `3D Odyssey Card`, `Scratchpad`, optional free-placement canvas) or fullscreen Today dashboard.
4. **Application Windows (`z_stack`):** [`WindowInteractionState`](file:///C:/MINDSETOS/bins/mindset-os/src/wm/mod.rs#L27) enforces `TOP_BAR_SAFE_AREA = 44.0` and `DOCK_SAFE_AREA = 72.0` (`clamp_window` min `400x280`, `clamp_widget` min `200x60`), Left/Right/Maximize snap targets, and unified window chrome (`[−]`, `[□]`, `[×]`).
5. **Floating Shell Chrome:** 3-Zone Top Bar with vector canvas [`MindSetLogoProgram`](file:///C:/MINDSETOS/bins/mindset-os/src/shell/top_bar.rs#L26), morphing obsidian **Dynamic Island** (`Compact`, `Search`, `ControlCenter`, `ActiveFocus`, `MaindySpeaking`), concentric Bottom Dock (`DOCK_OUTER_RADIUS = 22.0`, `DOCK_SHELL_PADDING = 10.0`, exact `DOCK_INNER_ICON_RADIUS = 12.0` + 14 hover springs `[Spring1D; 14]`), and floating Claymorphic **Maindy Orb**.
6. **Compile-Time Modal Overlay Slot:** Single `ActiveOverlay` enum (16 variants in [`crates/mindset-core/src/wm.rs`](file:///C:/MINDSETOS/crates/mindset-core/src/wm.rs)) guarantees two modals can never overlap.
7. **Topmost Click-Through Scrim:** [`ScrimOverlay`](file:///C:/MINDSETOS/bins/mindset-os/src/shell/scrim.rs#L16) implements `iced::advanced::widget::Widget` drawing brightness dim (`0.20..=1.0`) + warm Night Light quad (`rgba(1.0, 0.58, 0.18, 0.14)`) with `mouse::Interaction::None` so events pass through transparently.

### Dual-Cache 3D Odyssey Map & Zero-Idle Subscriptions
- **[`OdysseyMapProgram`](file:///C:/MINDSETOS/bins/mindset-os/src/shell/odyssey_map.rs#L44)** separates drawing into `static_road_cache` (recomputed only on resize/scroll/state change) and `dynamic_ambient_cache` (18 FPS breathing focus ring + drifting glow particles; completely paused when `mild_motion_enabled == false` or `tunnel_vision_active == true`). Perspective coordinates use [`project`](file:///C:/MINDSETOS/bins/mindset-os/src/shell/odyssey_map.rs#L63) with parallax `depth_factor = (1.0 - z).max(0.0)`.
- **`mindset-motion` Physics Engine:** [`Spring1D` / `Spring2D` / `SpringColor`](file:///C:/MINDSETOS/crates/mindset-motion/src/lib.rs) solve damped harmonic oscillation via **fixed `1/240s` sub-stepped semi-implicit Euler integration**, clamping input `dt` to `[0.0, 0.05]`, rejecting NaN/Inf, clamping velocity, and sleeping (`velocity = 0.0`) below `0.0005` under three presets:
  - `SnappyMicro` (`stiffness = 420.0`, `damping = 32.0`) — icons, Island pills
  - `FluidPanel` (`stiffness = 260.0`, `damping = 26.0`) — boot scale, drawers
  - `DeepFocus` (`stiffness = 90.0`, `damping = 18.0`) — tunnel vision transitions
- **`MindSetApp::subscription`:** Runs `1 Hz` clock/Pomodoro tick + `4 s` sysinfo tick + OS events; dynamically attaches `window::frames()` **only** when `!spring.is_at_rest()` across active springs or `--smoke-frames`.
- **Procedural Audio & i18n:** [`AudioPlayer`](file:///C:/MINDSETOS/bins/mindset-os/src/system/audio.rs#L139) streams OGG via `< 2 MB` `BufReader` or synthesizes brown-noise rainfall via a 64-bit XorShift PRNG + 1-pole low-pass filter (`ProceduralRainSource`) and C5-E5-G5 0.65s chime chords (`ProceduralChimeSource`). [`I18n`](file:///C:/MINDSETOS/bins/mindset-os/src/i18n/mod.rs#L58) embeds `en.json`, `ta.json`, and `ml.json` with 45 synchronized keys.

---

## 5. Spatial Hybrid Material System & Optical Math

Rather than using uniform GPU blur everywhere, MindSet OS enforces a strict material division across four theme palettes (`AlpineGlass`, `DarkSpace`, `VioletNebula`, `SolarAmber`):

1. **WCAG 2.1 Frosted Scrims (`theme/mod.rs`):** Implements `relative_luminance`, `wcag_contrast_ratio` (targeting `>= 4.5:1` AA and `>= 7.0:1` AAA), and `adaptive_frost_tint` blending a `28%` palette-matched tint into frosted surfaces so text remains legible across [`WallpaperProfile::BrightMinimalist`](file:///C:/MINDSETOS/bins/mindset-os/src/shell/wallpaper.rs#L15), `DarkNeon`, and `HighDetailBusy`.
2. **Neumorphism (`neumorphism.rs`):** Dual opposing shadows (top-left light bevel, bottom-right shadow) across `surface_base`, `surface_elevated`, and `surface_inset` containers with zero shader passes.
3. **Claymorphism (`claymorphism.rs`):** Double-nested container geometry (`#8F7BFF` -> `#5B52F0`) combining an inner top-left specular dome highlight (`offset: (-2.5, -2.5)`, `blur: 6.0`) with a soft tinted outer shadow (`offset: (2.0, 9.0)`, `blur: 22.0`), strictly reserved for Maindy AI UI elements (`clay_orb`, `clay_tutor_card`, `clay_capsule_card`).
4. **Analytical Liquidmorphism (`liquidmorphism.rs`):** Single-pass analytical optical math with physical constants `refractive_index = 1.45`, `fresnel_f0 = 0.04`, `light_azimuth_deg = 135.0`, and `shininess = 14.0`:
   - `sdf_rounded_box(point, half_extents, radius)`
   - `sdf_liquid_normal(point, half_extents, radius)` ($\nabla d(p)$ central finite difference with $\epsilon = 0.5$)
   - `directional_specular_rim(normal, 135.0, 14.0)` ($\max(\vec{n} \cdot \vec{l}_{135^\circ}, 0)^{14}$)
   - Schlick Fresnel `fresnel_sheen` ($R = f_0 + (1 - f_0)(1 - \cos\theta)^5$)
   - **Memory Proof (`LiquidMetrics`):** Uniform buffer footprint capped at `<= 262,144 bytes (256 KB)` across up to 64 surfaces vs `1920 * 1080 * 4 * 2 = 16,588,800 bytes` (`16.59 MB`) for a 2-pass offscreen glass blur — a **`63.28125x`** VRAM reduction.

---

## 6. Pure-Rust Domain Core & Gamification Engines

`crates/mindset-core` has **zero UI or OS dependencies**, enabling deterministic headless testing across every core state machine aggregated under [`MindSetCoreState`](file:///C:/MINDSETOS/crates/mindset-core/src/lib.rs#L51):

### `CapsulePlanner` & Adaptive Recalibration
- Reserves **10% Emergency Buffer Days** from total countdown days.
- Distributes active study days cleanly into `PreparationPhase`s:
  - `CoreFoundation` (**45%**)
  - `GapClosure` (**25%**)
  - `ExamSimulation` (**20%**)
  - `LockInTaper` (**10%**)
- Supports weekday vs weekend hours allocation, `recalibrate_for_checkin` (adjusts daily capsule duration & breaks by `EnergyLevel` + free hours), and `reconcile_elapsed_days` (auto-heals skipped days without piling overdue debt).
- Each daily capsule expands via `TrackBlueprint` ([bins/mindset-os/src/capsules/generator.rs](file:///C:/MINDSETOS/bins/mindset-os/src/capsules/generator.rs#L12)) into track-tailored 4-stage timings for `Class12BoardsTN600`, `Class12BoardsCBSE500`, `NEET720`, `JEE300`, `UPSC_TNPSC`, `CA`, `TechCareer`, and `Custom`.

### `ProofOfStudyGate` & Boss Battle Verification
State transitions enforce: `Locked` -> `Active` -> `ReadyForBoss` -> `BossFailedRetryNeeded` -> `Completed` / `SpeedrunMastered`.
- **100-Point Boss Breakdown (`DynamicExamGenerator`):**
  - Stage 1 (`RecallQuestion`): **30 pts**
  - Stage 2 (`AppliedQuestion`): **40 pts**
  - Stage 3 (`FeynmanPrompt`): **30 pts** (odd/even attempt variant rotation to block brute-force answer memorization)
- **Scoring & Anti-Cheat (`ProofOfStudyGate`):**
  $$\text{Total} = \max\left(0,\ (\text{S1} + \text{S2} + \text{S3}) - \min(10,\ \text{focus\_loss\_count} \times 2)\right)$$
  - `< 70`: Failure (`BossFailedRetryNeeded`), no completion credit
  - `>= 70`: **Gold** (`+100 XP`, 90% projected marks credit)
  - `>= 90`: **Platinum** (`+150 XP`, 100% projected marks credit)
  - `< 600s` & `>= 85`: **SpeedrunMastered** (`+200 XP` / Rest Shield bonus)
- **Gamification & Balance Engines (`engagement.rs`, `odyssey.rs`):**
  - `OdysseyJourneyState`: 5 syllabus biomes; `<60%` Silver Attempt, `60..79%` 1-Star Bronze, `80..94%` 2-Star Silver, `95..97%` 3-Star Gold, `>=98%` **State Board Crown**; Streak Shields (max `2` held).
  - `ExcuseRoastEngine`: Maps procrastination excuses to cinema-inspired witty roasts + 15s `RapidFormulaCheck`.
  - `BrainResetArcade`: 4x2 pair matching unlocked strictly inside break windows.
  - `FuturePostcardGenerator`: Deterministic milestone dispatches (`50%`, Streak Day 7, Boss wins).
  - `SyncPayload`: Offline export bundle integrity-guarded by FNV-1a checksum.

---

## 7. Exam Intelligence, Rubric Grading & Competitive MCQ Engines

Inside `crates/mindset-core/src/agent/`:

1. **`ExamScoutAgent` ([exam_scout.rs](file:///C:/MINDSETOS/crates/mindset-core/src/agent/exam_scout.rs)):**
   - Ships **6 built-in profiles** via `ExamProfile::all_builtin()`: `tn_class_12_board` (`600`, target `590`), `neet_ug` (`720`, target `680`), `jee_main` (`300`, target `250`), `tnpsc_group_1` (`300`, target `240`), `ca_foundation` (`400`, target `320`), `upsc_cse_prelims` (`200`, target `120`).
   - Classifies every syllabus unit into `RoiQuadrant`: `Goldmine` (P1) -> `Heavyweight` (P2) -> `QuickWin` (P3) -> `Trap` (P4).
   - Computes `safety_buffer_marks = min(target + 0.025 * total_marks, total_marks) - target` and `total_score_gap`.
2. **`FeynmanGrader` ([ollama_grader.rs](file:///C:/MINDSETOS/crates/mindset-core/src/agent/ollama_grader.rs#L1173)):**
   - Wraps student text inside sanitized `<student_response>` delimiters to mitigate prompt injection, calls local Ollama over raw Tokio `TcpStream` HTTP with a strict **`4000 ms` timeout** and `"format": "json"`, `"temperature": 0.1`.
   - Seamlessly degrades to `grade_offline_fallback` (rubric keyword + banned gibberish filter) if Ollama is unavailable.
3. **`ExamReviewer` ([exam_reviewer.rs](file:///C:/MINDSETOS/crates/mindset-core/src/agent/exam_reviewer.rs)):**
   - Parses both plaintext/Markdown and PDF exam papers directly via `mindset_sys::fs::document::PdfEngine::parse`.
   - Applies high-achiever State Board deduction rules: `DED-SI-UNIT` (`-0.5`), `DED-DIAGRAM-LABEL` (`-1.0`), `DED-DERIVATION-STEP` (`-0.5`), `DED-SIGNIFICANT-FIGS` (`-0.5`), emitting itemized criterion status, red-pen annotations, loss categories, and Crown award check (`>= 98.0%`).
4. **`CompetitiveMcqGenerator` ([mcq_generator.rs](file:///C:/MINDSETOS/crates/mindset-core/src/agent/mcq_generator.rs)):**
   - Supports `SingleCorrect`, `Numerical`, and `MultiStatementElimination` across exact official marking schemes (`+4/-1` JEE, `1.5/0` TNPSC bilingual Tamil/English Unit 8 & Unit 9, `2.0/-0.6666` UPSC CSE), plus `DistractorNote` trap analysis and dynamic JSON benchmark loading.

---

## 8. OS Kernel Substrate, Process Limits, Auth, Updates & Recovery

`crates/mindset-sys` provides hardware and OS primitives cleanly gated via `#[cfg(target_os = "linux")]` and `#[cfg(target_os = "windows")]`:

- **Boot & Service Orchestration (`kernel/`):**
  - `KernelBootSequencer` transitions atomically through `BootInit` -> `DbMigrate` -> `HardwareProbe` -> `ServiceRegister` -> `SystemReady`.
  - `ServiceRegistry` manages 6 supervised services (`SchedulerService`, `MemoryWatchdogService` enforcing `<120 MB`, `HardwareProbeService`, `OllamaHealthService`, `AuthService`, `StorageService`).
  - `EventBus`: Tokio `broadcast` channel paired with a 200-entry circular ring buffer; `KernelScheduler`: 15s polling loop, daily circadian triggers (`06:00`, `08:00`, `19:00`, `22:00`), and Win32 `EmptyWorkingSet` trim at >85% RAM pressure; `PowerManager`: sleeps gracefully by posting Ollama `keep_alive: 0` eviction and `PRAGMA wal_checkpoint(TRUNCATE)`.
- **Biometric & Credential Auth (`auth/`):**
  - `bcrypt` password/PIN hashing (cost `12`), brute-force rate limiter (`5` failed attempts -> `30s` timed lockout synced with `LockScreenState`), `FaceUnlock` L2-normalized 128-dim MobileFaceNet cosine similarity (`>= 0.82` acceptance threshold), Linux `fprintd` fingerprint bridge, and 3-minute cached UAC elevation tokens.
- **Process Throttling & Self-Healing (`monitor/`):**
  - `CgroupsLimiter`: Creates `/sys/fs/cgroup/mindset_limits/proc_<pid>` on Linux enforcing `memory.max` and `cpu.max` quotas against background distraction/orphan tasks (Win32 priority throttling equivalent).
  - `SelfHealingDoctor`: Checks SQLite integrity, disk headroom, Ollama health, and runtime invariants.
- **Atomic OTA, Rollback & Standalone Recovery (`updater/`, `recovery.rs`):**
  - `OtaUpdater`: 4 channels (`Stable`, `Beta`, `ExamSafeFreeze`, `Nightly`), Ed25519 signature verification before staging.
  - `AtomicRollbackManager`: A/B slot / `ostree` / `rpm-ostree` rollback guarded by a 5-second startup health watchdog; paired with `RecoveryEngine` providing 6 rescue actions (DB backup restore, reset network shields, factory reset prefs, roll back slot).
- **Hardware & Networking (`devices/*`, `network.rs`):**
  - Cross-OS `NetworkManager` probes Linux `nmcli` / Windows `netsh` SSID & link metrics, validating live routing via real TCP connects to `1.1.1.1:53` and `8.8.8.8:53`; device subsystems cover BlueZ Bluetooth, ACPI/UPower governors, PipeWire/ALSA media sinks, and USB peripherals.

---

## 9. Dual-Database SQLite Architecture, WAL Pragmas & HLC Sync

MindSet OS isolates private local state from conflict-resolvable sync deltas while tuning SQLite for low-RAM SSD longevity:

1. **System Core & HLC Engine (`crates/mindset-sys/src/db/`):**
   - Splits storage into **`local_core.sqlite`** (personal settings/blobs) and **`sync_oplog.sqlite`** (replicated operation deltas).
   - `MigrationManager` runs transactional versioned DDL (`v2` current), automatically writing a pre-migration `.backup.sqlite` snapshot and running `PRAGMA integrity_check` before swapping.
   - `HybridLogicalClock` generates globally sortable causal timestamps `<wall_ms>:<counter>:<device_id>` with Last-Write-Wins (LWW) per field and non-destructive journal conflict capture.
2. **Application Shell Database (`bins/mindset-os/src/storage/db.rs`):**
   - Opens pooled/short-lived connections configured with `WAL` journal mode, `synchronous = NORMAL`, `mmap_size = 33554432` (32 MB), and bounded `cache_size = -8000` (8 MB RAM cap).
   - **15 Primary Tables:** `user_profile`, `chat_threads` (with `rolling_summary`), `chat_messages` (cascade FK), `user_memories`, `daily_capsules`, `daily_checkins`, `capsule_plans`, `installed_ms_apps`, `student_mistake_log`, `leitner_cards`, `scratchpad_notes`, `widget_layouts`, `ai_provider_config`, `ai_activity_log`, `auth_credentials` — plus forward-compatible `ALTER TABLE` schema migrations for multi-track student fields (`career_track`, `current_mock_score`, `school_or_work_hours`, `mild_motion_enabled`, `language_code`).

---

## 10. Pure-Rust Document Engine & Vault Security

Rather than shelling out to Poppler, Python, or LibreOffice inside the OS, [crates/mindset-sys/src/fs/](file:///C:/MINDSETOS/crates/mindset-sys/src/fs/document.rs) implements document parsing, editing, and serialization natively in Rust:

- **Cross-OS Path Jail (`resolve_safe_path` in [explorer.rs](file:///C:/MINDSETOS/crates/mindset-sys/src/fs/explorer.rs#L200-L295)):**
  - Normalizes both `/` and Windows `\` separators prior to component parsing so Windows-style traversals (`..\..\etc\passwd`) and drive-letter prefixes (`C:\`) are blocked *even when compiled on Linux*.
  - Canonicalizes existing targets (`fs::canonicalize` with `\\?\` verbatim stripping) to defeat symlink escapes out of the Study Vault.
  - All saves write to `.tmp` sibling files followed by atomic `fs::rename` (plus soft Recycle Bin restore/empty and ZIP compression/extraction).
- **Pure-Rust Multi-Format Engines (`document.rs`):**
  - **`PdfEngine`:** Verifies `%PDF` magic header + `obj`/`endobj` structure, extracts `/Title`/`/Author`/`/Producer`/`/Subject`/`/CreationDate`, decompresses FlateDecode streams via `flate2`, extracts per-page text runs, and synthesizes valid multi-page PDF byte streams (`PdfEngine::generate_pdf`).
  - **`PptxEngine`:** Unpacks OpenXML `.pptx` ZIP containers via `zip` + `quick-xml`, naturally sorts `ppt/slides/slide{N}.xml`, extracts speaker notes (`ppt/notesSlides/notesSlide{N}.xml`), supports in-place text edits, and repacks valid `.pptx` archives preserving unmodified slide XML parts.
  - **`LegacyPptEngine`:** Safely parses binary OLE2 `.ppt` record headers (`0x0F9F` Slide boundary, `0x0FA8` UTF-16LE `TextCharsAtom`, `0x0FA9` ANSI `TextBytesAtom`) with saturating bounds checks so malformed binaries never panic.

---

## 11. Maindy AI: Hybrid Routing, RAG Vault, `<os_action>` Security & Bilingual TTS

```mermaid
flowchart TB
    Query["Student Input\n(Thanglish / Tamil / Malayalam / English)"] --> Sanitize["PromptGuard Sanitizer (<= 2048 chars)\n+ Personalized Profile/Memory/Capsule Context"]
    Sanitize --> FastPath{"Deterministic Fast-Path < 5ms\nor <os_action> XML tag?"}
    FastPath -->|"Tool Needed"| PermGate{"Is Action Sensitive\nor Destructive?"}
    PermGate -->|"Auto-Safe: Capsule / Sprint / UI"| ExecBridge["MaindySystemBridge\nWrites JSON Capsule / Updates State"]
    PermGate -->|"Read Vault / List Dir / Delete / Shutdown"| Modal["Security Interlock Modal\nAllow Once / Session / Deny -> SQLite Log"]
    FastPath -->|"Inference Needed"| Cascade["HybridAiEngine 3-Tier Cascade"]
    Cascade -->|"1. BYOK Key Present"| Cloud["Gemini / Groq / OpenAI / OpenRouter"]
    Cascade -->|"2. Cloud Absent/Fail & RAM >= 3584 MB"| Ollama["Local Ollama NDJSON Stream\n(keep_alive: 2m -> Evict keep_alive: 0)"]
    Cascade -->|"3. Offline / Unreachable"| Offline["OfflineStudyHelper (< 1ms Deterministic Formula/Action Engine)"]
    Cloud & Ollama & Offline --> DualText["DualTextResult:\nDisplay Text + Phonetic Speech Text"]
    DualText --> Voice["VoiceEngine Waterfall:\nEdge Neural (~4MB) -> Piper ONNX (<60MB) -> OS Native"]
```

### Key Subsystems
1. **3-Tier Hybrid Streaming (`ai/provider.rs`, `ai/engine.rs`, `stream_bridge.rs`):** Checks BYOK cloud APIs (Google Gemini, Groq, OpenAI, OpenRouter, custom base URLs over `rustls-tls`) -> local Ollama NDJSON stream (`gemma2:2b`, `gemma3:1b`, `qwen2.5:1.5b`, `llama3.2:1b`, enforcing `total_ram >= 3584 MB`) -> `OfflineStudyHelper` zero-failure deterministic responses, delivered lock-free over `sync_channel` (`AiStreamBridge`).
2. **Pure-Rust RAG Vault & Academic Search (`mindset-intelligence`):**
   - [`RagVault`](file:///C:/MINDSETOS/crates/mindset-intelligence/src/rag_vault.rs) chunks PDFs under `~/.mindset_data/vault/` into ~500-character overlapping blocks preserving exact page numbers & LaTeX/formula tokens, ranking matches via TF-overlap cosine similarity and storing indexed vectors cleanly.
   - [`AcademicSearchEngine`](file:///C:/MINDSETOS/crates/mindset-intelligence/src/search_engine.rs) queries OpenAlex, arXiv, Wikimedia, and DuckDuckGo after filtering ad/tracker hosts.
3. **Personalization & Goal Guard (`personalization.rs`, `goal_bridge.rs`):** Tracks `DailyFatigueCheckin`, logs misconceptions in `student_mistake_log`, schedules **5-Box Leitner Spaced Repetition** (`1d -> 3d -> 7d -> 14d -> 30d`), and prohibits Maindy from fabricating unverified exam mark completion.
4. **Permission-Gated `<os_action>` Tool Execution (`agent_tools.rs`, `ai/agent.rs`, `maindy_system_bridge.rs`):**
   - `AgentAction` / `MaindyOsAction` enforce a strict two-gate boundary: file system inspection (`ListFolder`, `ReadDocument` capped at `MAX_DOCUMENT_READ_BYTES = 16 KB` inside `resolve_vault_path`), external browser/system mutations, and destructive actions (`DeleteVaultFile`, `PowerOffConfirm`) trigger [permission_modal.rs](file:///C:/MINDSETOS/bins/mindset-os/src/views/permission_modal.rs) (`Allow Once`, `Allow This Session` via `session_allowed_folders`, or `Deny`), recording every attempt to `ai_activity_log`.
5. **Dual-Text Bilingual NLP & Low-RAM TTS (`ai/persona.rs`, `ai/tts.rs`):** Classifies Thanglish queries into `SubjectEntity` + `AcademicIntent`, converts LaTeX expressions & Thanglish spellings via `expand_latex_to_phonetic_speech` / `thanglish_to_tamil_phonetic` into natural spoken phonetic text (`DualTextResult`), and synthesizes audio across `VoiceEngine`'s 3-tier waterfall (`Edge Neural TTS` ~4 MB `ta-IN-ValluvarNeural` / `en-IN-NeerjaNeural` -> offline `Piper ONNX` `<60 MB` -> `spd-say` / WinRT fallback).

---

## 12. Focus Integrity Daemon, Chromium MV3 Bridge & Network Doctor

- **Standalone Focus Guard (`services/mindset-focus-guard` + `mindset-focus-policy`):** Independent binary daemon polling `sysinfo::System` every **3 seconds** to enforce app blacklists and study window schedules via `PolicyEvaluator` even if desktop windows minimize.
- **Browser & Web Protection (`crates/mindset-net`):**
  - `PolicyGuard`: Strips incognito/guest/extension-disable CLI flags (`--incognito`, `--inprivate`, `--guest`, `--disable-extensions`), blocks `Ctrl+Shift+N/P` & `chrome://extensions`, upgrades `http://` -> `https://`, and audits violations in SQLite (`browser_integrity_log`).
  - `AdBlockFilter` & `ChromiumEngineBridge`: Programmatically generates a **Chromium Manifest V3 (`manifest.json` + `rules.json` + `mindset_shield_inject.js`)** extension blocking known tracker domains, seeds academic bookmarks, and spawns isolated Chromium/Chrome/Edge study windows.
  - `EntertainmentShield`: Unbreakable `ACADEMIC_WHITELIST` takes strict precedence over OTT/social/gaming blocks.
  - `YoutubeGuard` + Native **[YouTube Study](file:///C:/MINDSETOS/bins/mindset-os/src/apps/youtube_study.rs)**: Regex/DOM hard block on `/shorts/` URLs + SQLite **`45 minute/day`** video quota; native in-OS lecture player queries 3 rotating Piped mirrors (`3s` timeout) with instant fallback to curated offline TN 12th/NCERT/JEE/NEET/UPSC playlists and side-by-side notes.
  - `InternetTroubleshooter`: 7-stage diagnostics + 5 repairs including Cloudflare Family DNS (`1.1.1.3`).

---

## 13. MindStore `.ms` Packaging & MindSet Connect Protocol

### 1. MindStore `.ms` Archive Format (`crates/mindset-sys/src/store/ms_package.rs`)
- **Structure:** Standard `.zip` archive named `<id>.ms` containing `manifest.ms.json` (`id`, `name`, `version`, `author`, `summary`, `category`, `kind: NativeApplet | SyllabusPack | WebStudyApp | LinuxBinary`, `sha256`, `permissions`, `entrypoint`, optional `default_url`) plus applet assets under `~/.local/share/mindset-os/apps/<id>/`.
- **Security Checks:** Verifies SHA-256 checksum via `sha2::Sha256`, extracts every ZIP entry strictly through `crate::fs::explorer::resolve_safe_path` to eliminate Zip-Slip attacks, sets Unix `0o755` permissions on verified `LinuxBinary` entrypoints, and registers installs in `installed_ms_apps`.
- **Built-in Catalog:** Ships `tn-class12-formulas`, `periodic-table-studio`, `geogebra-study`, and `wikipedia-study-hub`, plus custom local `.ms` package import via [mindstore.rs](file:///C:/MINDSETOS/bins/mindset-os/src/apps/mindstore.rs).

### 2. MindSet Connect Wire Protocol (`crates/mindset-connect-protocol`, `crates/mindset-sys/src/connect`)
- **Framing & Limits (`frame.rs`):** Length-prefixed binary/control protocol bounded strictly at `MAX_FRAME_PAYLOAD_BYTES = 16 MB` and `MAX_CONTROL_MESSAGE_BYTES = 2 MB`.
- **QR Handshake & Revocation (`pairing.rs`):** Ephemeral public-key exchange in `QrPairingPayload`, trusted device persistence, and instant device revocation records.
- **Sync Safety & OTP Privacy (`sync_engine.rs`, `security_audit.rs`):**
  - Enforces **Rule 1**: remote peers exchange delta `SyncOplogItem` records and may **never overwrite raw `local_core.sqlite`**.
  - Conflicts default safely to `KeepBoth` preservation.
  - Cross-device clipboard inspection strips SMS OTPs, financial strings, and `Bearer` credentials automatically; logs every remote action in `ConnectAuditEntry`; supports Continuity Handoff, remote vault preview, document scan ingestion, and wireless mic/webcam hardware bridges.

---

## 14. Bootable Debian 13 ("Trixie") Wayland Live ISO Pipeline & CI/CD Engineering

The complete Linux distribution recipe lives in [`iso-builder/`](file:///C:/MINDSETOS/iso-builder) and executes reproducibly inside [`debian:trixie` Docker containers in GitHub Actions](file:///C:/MINDSETOS/.github/workflows/build-iso.yml):

```mermaid
flowchart TB
    CI["GitHub Actions (ubuntu-24.04)\nCompile Release Binaries inside debian:trixie Docker\n(mindset-shell, mindset-os, mindset-focus-guard)"] --> LB["live-build (iso-builder/auto/config)\nDebian 13 Trixie amd64 iso-hybrid\ngrub-efi + syslinux + non-free-firmware"]
    LB --> Hooks["Live Chroot & Binary Hooks\n010-enable-services | 020-configure-autologin | 030-branding-grub"]
    Hooks --> ISO["mindset-os-amd64.hybrid.iso (< 2.5 GB)\nVerify xorriso El Torito + QEMU Boot Test"]

    subgraph BootChain["Live / Installed OS Runtime Boot Sequence"]
        GRUB["GRUB2 / ISOLINUX\nL.K.S Branding + timezone=Asia/Kolkata + persistence"] --> Systemd["systemd + getty@tty1 + greetd\n(/etc/greetd/config.toml -> initial_session as live)"]
        Systemd --> Session["/usr/local/bin/mindset-session\nDetects VM (systemd-detect-virt) -> WLR_RENDERER=pixman\nLaunches dbus-run-session -- labwc"]
        Session --> Auto["labwc/autostart\npipewire + wireplumber + pipewire-pulse\n-> /usr/local/bin/mindset-os-launch"]
        Auto --> Launch["mindset-os-launch\nProbes vulkaninfo -> Vulkan GPU or gl/llvmpipe fallback\nSupervises mindset-shell (up to 5 restarts)"]
    end
```

### Included Linux System Stack (`mindset.list.chroot`)
- **Wayland Compositor & Login:** `labwc`, `greetd`, `wlr-randr`, `xwayland`, `dbus-user-session`.
- **Audio, Network & Power:** `pipewire`, `pipewire-pulse`, `wireplumber`, `network-manager`, `bluez`, `upower`, `speech-dispatcher`.
- **Hardware Drivers & Firmware:** `firmware-iwlwifi`, `firmware-realtek`, `firmware-atheros`, `mesa-vulkan-drivers`, `mesa-utils`, `vulkan-tools`.
- **Browser & Installer:** `chromium`, `calamares`, `calamares-settings-debian`, `fonts-noto-core`, `fonts-noto-extra`.

### Documented CI & `live-build` Engineering Fixes (Git History `f30fc35`..`3025c9c`)
Building Debian Testing (`Trixie`) live images surfaced several real-world systems hurdles that are permanently fixed in the repository:
1. **Recursive `auto/build` Loop (`23aa0d4`):** Fixed Debian `live-build` infinite self-invocation by delegating cleanly to `lb build noauto`.
2. **`Trixie` Archive Scraping & Security Mirror (`bf36fc9`, `fd307aa`, `584148a`, `a01d51e`):** Removed unsupported flags, added `--security false` (since testing lacks security pockets), specified `--linux-flavours amd64` to avoid `Contents-amd64.gz` 404 failures, and pinned fast canonical Debian mirrors with network retries.
3. **CRLF & Cache Permissions (`db42170`, `build-iso.yml`):** Normalized Windows line endings via `dos2unix` before Docker execution and excluded root-owned chroot build directories from GitHub Actions `hashFiles` globs.
4. **Cross-Platform Path & Network Parity (`b00a718`, `3025c9c`):** Separated Windows/Unix path traversal checks, switched headless CI boot smoke tests from KVM-only to `accel=kvm:tcg` inside `qemu-system-x86_64`, and aligned Linux NetworkManager connectivity checks.

---

## 15. Verification Infrastructure: Custom Inspectors, MCP Servers & 4-Tier E2E Suite

MindSet OS pairs automated Rust tests with domain-specific architectural and cognitive inspection tooling:

### 1. Continuous Integration Pipeline ([.github/workflows/ci.yml](file:///C:/MINDSETOS/.github/workflows/ci.yml))
- Installs Linux Wayland/X11/audio dev headers (`libasound2-dev`, `libxkbcommon-dev`, `libwayland-dev`, `libvulkan-dev`, `libsqlite3-dev`, `libudev-dev`).
- Gates every commit on `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings` (strict zero-warning gate), and `cargo test --workspace`.

### 2. Pure-Rust Workspace Verifier (`crates/whole_inspector_plugin`)
- Standalone library + CLI (`cargo run -p whole_inspector_plugin -- --root .`) executing **7 strict read-only audit modules** (`files_hygiene`, `deps_build`, `os_capabilities`, `iso_readiness`, `ui_theme_i18n`, `ai_agent_tts`, `student_features`) compiled by `ReportGenerator::compile` into scored verdicts (Exit `0`: Demo/OS Ready `>=80`, Exit `1`: Warnings `>=60`, Exit `2`: Critical Blockers). *(Note: `WHOLE_INSPECTOR_REPORT.md` in the root records an earlier `86/100` snapshot prior to FreeTube/Openbox removal in `15bcd39`.)*

### 3. Custom Agent MCP Servers (`.agents/mcp-servers/`)
- **`MORPHISSMS_INSPECTOR` (`index.mjs`, 903 lines):** Exposes `scan_morphism_tokens`, `audit_lighting_consistency`, and `evaluate_morphism_quality` over JSON-RPC stdio—auditing translucency bounds ($0.08 \le \alpha \le 0.25$ for pure glass vs scrims), blur budgets ($\sigma \le 64\text{px}$), top-left $135^\circ$ light vectors, claymorphic dual shadows, and neomorphic surface continuity ($\Delta L^* \le 8\%$).
- **`NERO-ENGAGEING-INSPECTOR` (`index.mjs`, 850 lines):** Exposes `scan_ui_engagement`, `check_contrast_ergonomics`, and `generate_engagement_scorecard` enforcing a **100-point 6-pillar Cognitive UX Rubric**: Cognitive Load & Hick's Law (**20**), Attention Anchoring & Visual Hierarchy (**20**), Dopamine & Micro-Reward Loops (**20**), Distraction Shielding (**15**), Eye-Strain Ergonomics (**15**), Emotional Resonance & Student Agency (**10**).

### 4. Four-Tier Headless E2E Test Suite (`tests/`, `266` Tests + `302` Unit Tests = `568` Total)
Powered by [`HeadlessHarness`](file:///C:/MINDSETOS/tests/helpers/headless_harness.rs#L22), which spins up isolated `tempfile::TempDir` vaults, production SQLite WAL schemas, seeded test profiles (`"Mapla"` targeting `590/600`), and synchronous `MindSetApp::update(Message)` dispatching without GPU allocations:

| Tier | Scope | Test Files & Verified Test Count |
| :--- | :--- | :--- |
| **Tier 1 — Core Feature Contracts** | Shell/WM, Odyssey map, FS/PDF/PPTX, Maindy AI/RAG, Exam Reviewer/Scout/MCQ, Voice/TTS | **120** (`r1_shell`: 30, `r2_odyssey`: 20, `r3_fs`: 20, `r4_maindy`: 20, `r5_exam`: 15, `r6_voice`: 15) |
| **Tier 2 — Adversarial Boundaries** | Symlink/backslash escapes, corrupted binaries, lockout bounds, NaN spring recovery, negative mark caps | **120** (`r1_shell`: 30, `r2_odyssey`: 20, `r3_fs`: 20, `r4_maindy`: 20, `r5_exam`: 15, `r6_voice`: 15) |
| **Tier 3 — Combinatorial Interaction** | Cross-feature state mutations (`cross_feature_tests`: Exam -> Boss -> Odyssey -> Balance -> Persistence) | **18** (`tests/tier3_combinatorial/cross_feature_tests.rs`) |
| **Tier 4 — Real Student Workloads** | End-to-end 30-day & multi-day student simulations + MCQ/PDF benchmarks | **8** (`tests/tier4_real_workloads/student_workflows.rs` + `tests/benchmarks/`) |
| **Inline Crate & Binary Unit Tests** | Direct invariant tests inside `crates/*`, `bins/mindset-os`, `services/*`, `whole_inspector_plugin` | **302** |
| **Total Verified Test Functions** | Full workspace `#[test]` + `#[tokio::test]` count at `HEAD = 15bcd39` | **568** |

---

*Prepared for L.K.S — MindSet OS Engineering Documentation Suite (`HEAD = 15bcd39`).*
