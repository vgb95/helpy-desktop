# Helpy Product & Enterprise Roadmap (v0.2 to v2.0)

## 1. Strategic Positioning: Surpassing Addys.ai & Capturing Enterprise

Addys.ai positions itself as an autonomous post-meeting execution agent (drafting emails, updating CRMs, scheduling calendar invites) with human-in-the-loop approval. However, Addys relies on cloud-only inference and closed integrations, resulting in metered task pricing ($19 / $99 / $199 per month) and compliance blockers for privacy-sensitive organizations.

Meanwhile, enterprise conversation intelligence platforms such as **Gong** and **Clari Copilot** charge **$100 to $200+ per seat/month** plus **$5,000 to $50,000+ in annual platform fees**, while still forcing intrusive virtual bots into calls or storing raw recordings on third-party clouds.

**Helpy's Structural Advantage:**
1. **Dual Local / Cloud / Hybrid AI Engine**: Users choose per workspace or per meeting between **$0 marginal-cost local inference** (Ollama / `llama-server` / `whisper.cpp` / `mlx-whisper`), **zero-RAM cloud inference** (OpenRouter including `openrouter/free` + `:free` models with strict schema fallback, and Groq Whisper Turbo at $0.04/hr), or **hybrid** (local VAD silence filtering + cloud transcription/LLM).
2. **Bot-Free Dual-Channel Capture**: Separate `me` (microphone) and `others` (system audio) tracks with millisecond timestamps enable exact talk-to-listen ratios and monologue detection without cloud diarization or virtual call bots.
3. **Human-in-the-Loop Hybrid Notes + Action Inbox**: Manual Markdown notes take top precedence over raw transcripts, and post-meeting follow-ups (email, chat, CRM, MCP tools) pass through an editable preview and approval inbox.
4. **Open Extensibility (MCP Client + Connectors)**: Native MCP client support allows teams to connect internal CRMs, issue trackers, and databases without waiting for bespoke vendor integrations.

---

## 2. Phased Product Roadmap

### Phase A — v0.2 "Daily Driver" (Immediate Focus)
Goal: Zero-friction daily utility on macOS with modern desktop UX, choice of local or cloud models, automatic meeting detection, calendar context, and core analytics.

- **Dual Local + Cloud AI Pipeline**:
  - Native **OpenRouter** backend (`https://openrouter.ai/api/v1`) supporting `openrouter/free` and `:free` models, with automatic fallback when an upstream free provider rejects `response_format: json_schema`, feeding strict local `#[serde(deny_unknown_fields)]` validation and auto-repair retries.
  - **Cloud Whisper STT** driver (`GroqWhisper` at `whisper-large-v3-turbo`, and `OpenAiWhisper`) using pure-Rust `multipart/form-data` WAV uploads with OS Keychain secret isolation.
  - Two-step **Onboarding Wizard** letting new users pick Cloud Fast Start (OpenRouter Free / Groq) or 100% Private Local mode immediately.
- **Modern Desktop UI v2**:
  - Native macOS Dark Mode (default) and Light Mode toggle (`zinc` surface palette, glass headers, clean typography).
  - Global **Command Palette (`⌘K` / `Ctrl+K`)** for instant FTS5 meeting search, Start/Stop recording, view switching, and diagnostics.
  - Floating Recording HUD during active calls, Markdown quick-insert chips (`+ Decision`, `+ Action`, `+ Risk`), and a Post-Meeting **Action Inbox** with progress tracking and inline editable dispatch previews.
- **macOS Call Detector**:
  - Lightweight process probe detecting active video/audio conferencing apps (`zoom.us`, Microsoft Teams, Slack, Discord, Webex, FaceTime) with cooldown deduplication and one-click notification banner to start recording.
- **Native macOS Calendar (`EventKit`)**:
  - Local `EventKit` Objective-C FFI bridge reading upcoming events and attendee names/emails without external OAuth friction.
  - **Pre-Meeting Brief** cross-referencing upcoming attendees/titles against SQLite FTS5 meeting history to surface prior summaries and unresolved action items.
- **Conversation & Management Analytics Core**:
  - Per-meeting metrics (`duration_seconds`, `me_talk_ms`, `others_talk_ms`, `talk_to_listen_ratio`, `longest_me_monologue_ms`, `action_items_completed`, `speed_to_follow_up_seconds`, `risk_alert_count`).
  - Workspace aggregation (`total_meetings`, `total_call_minutes`, `avg_talk_to_listen_ratio`, `action_completion_rate`, daily bar series, configurable keyword tracker hits).
  - **Level 1 Privacy-Safe Edge Telemetry Export** producing aggregate KPI JSON with zero raw transcripts, notes, or attendee PII.

---

### Phase B — v0.5 "Addys Killer" (Context, Execution & Memory)
Goal: Automate pre-call preparation and post-call execution across user apps.

- **Semantic Multi-Meeting Memory ("Ask Helpy")**:
  - Enable `sqlite-vec` vector indexing alongside SQLite FTS5 for hybrid semantic Q&A across all historical calls with clickable timestamp citations.
- **Real OAuth2 PKCE Execution + MCP Client**:
  - Complete OAuth2 PKCE flows (extending `oauth_v1.rs`) to create native Gmail/Outlook drafts, Google Calendar follow-up invites, Notion pages, and Linear/HubSpot/Pipedrive/Attio updates.
  - Embedded **Helpy MCP Client** allowing any local or remote MCP server tool call to be proposed by the post-meeting agent and approved in the Action Inbox.
- **Meeting Playbooks & Custom Vocabulary**:
  - Selectable call playbooks (Sales Discovery, Executive 1:1, Candidate Interview, Client Advisory) customizing prompts and evaluation criteria.
  - Custom client/domain vocabulary injected into Whisper prompts for high-precision proper noun recognition.

---

### Phase C — v1.0 "Commercial & Individual Scale"
Goal: Zero-terminal installation, automated updates, cross-platform desktop coverage, and billing.

- **Apple Developer ID Signing, Notarization & Auto-Updater**:
  - Signed/notarized `.app` and `.dmg` builds eliminating Gatekeeper prompts and preserving macOS Microphone/ScreenCaptureKit permissions across `tauri-plugin-updater` updates.
- **One-Click Local Model Manager**:
  - Bundled `whisper.cpp` (Metal) and `llama-server` sidecars with in-app model downloader and RAM-aware defaults (`gemma3:4b` for 8 GB, `qwen2.5:7b` for 16 GB+).
- **Windows WASAPI Loopback Support**:
  - Implement `WindowsAudioCapturer` on the existing `AudioCapturer` trait to unlock sales and executive teams on Windows.
- **Web Portal, Billing & Helpy Managed Cloud ZDR**:
  - Merchant of Record checkout (Polar.sh / Lemon Squeezy) with Ed25519 Keychain license verification.
  - Optional Managed Cloud Zero-Data-Retention gateway for paying users who do not want to manage third-party API keys.
  - Lightweight iOS/Android companion for in-person meetings synced securely to the desktop database.

---

### Phase D — v2.0 "Helpy Enterprise & Management Intelligence"
Goal: Win B2B sales, consulting, legal, and engineering organizations with actionable management insights and strict European compliance.

- **Manager & Executive Analytics Dashboard (Web Console)**:
  - **Team Activity & Capacity**: Meetings per rep/team, total call minutes, average duration, internal vs. external client call mix.
  - **Conversation Dynamics**: Team-wide Talk-to-Listen distributions, monologue alerts, question density, and coaching benchmarks.
  - **Execution Discipline**: Action item completion rates and Speed-to-Follow-Up SLAs from call end to outbound dispatch.
  - **Market & Deal Intelligence**: Global keyword/competitor/objection trackers, automated MEDDIC/BANT playbook scorecards, and weekly Executive Digest summaries.
- **Privacy-Tiered Telemetry Architecture**:
  - **Tier 1 (Metrics-Only Edge Privacy)**: Audio and transcripts remain strictly on the employee laptop; only aggregate KPIs and tracker counts sync to management.
  - **Tier 2 (Structured Insights)**: Aggregate metrics plus structured summaries, decisions, risks, and action items sync (no raw audio/transcript).
  - **Tier 3 (Full Coaching & Audit)**: Full encrypted archive in EU Cloud or customer BYOC VPC with configurable GDPR recording consent flows.
- **Enterprise Governance**:
  - SSO / SAML (Okta, Microsoft Entra ID, Google Workspace), Role-Based Access Control (Employee, Team Lead, Director, Admin, Auditor), and MDM policy enforcement (locking connectors or mandating local-only inference).

---

## 3. Recommended Pricing Strategy

| Tier | Suggested Price | Target Audience | Key Value Proposition |
| :--- | :--- | :--- | :--- |
| **Starter (Free)** | **$0** | Viral adoption & developers | Bring-your-own local models (Ollama/Whisper) or OpenRouter `:free` / Groq keys, 10-meeting history window, local connectors (Markdown, `.eml`, `wa.me`). |
| **Pro** | **$19/mo** ($15/mo annual) | Founders, consultants, AEs | Unlimited local & ZDR cloud meetings, Call Detector, Calendar Briefs, Ask Helpy semantic memory, OAuth integrations, and MCP Client. |
| **Team / Growth** | **$49/seat/mo** (min 3 seats) | Sales teams, agencies, CS | Everything in Pro + **Manager Dashboard** (call counts, total call minutes, talk-to-listen ratio, speed-to-follow-up, basic trackers), CRM sync, shared playbooks. |
| **Enterprise** | **$79-$99/seat/mo** + annual platform fee | Mid-market, legal, finance, B2B | Full Management Intelligence (scorecards, deal risk, executive digests), Privacy-Tiered Telemetry / BYOC, SSO/SAML, RBAC, and MDM connector governance. |
