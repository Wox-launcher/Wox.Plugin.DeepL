# Wox.Plugin.DeepL

Fast, keyboard-first DeepL translation plugin for Wox — with one-key floating popup translation, in-place selection replacement, guided hotkey onboarding, and background quota tracking.

![](assets/snapshot.png)

## Install

```bash
wpm install deepl
```

## Features

### One-Key Floating Popup (`deepl show`)

Bind a global silent Query Hotkey to `deepl show {wox:selected_text}` to translate any selected text right beside your cursor without opening Wox.

- **Keyboard-first controls**: `Enter` copies the translation and closes the popup, `Shift+Enter` pastes over the original selection and closes, and `Esc` closes.
- **Pin & reuse in place**: Click the pin icon to keep the popup open across focus changes. Triggering `deepl show` again while pinned reuses the same window in place — preserving its position, pin state, and original-text toggle.
- **Tooltips & comparison**: Every icon button shows a clear tooltip with its shortcut hint. Switch target languages on the fly or expand the original text for side-by-side comparison.

![](assets/popup.gif)

### One-Key In-Place Replace (`deepl replace`)

Bind a global silent Query Hotkey to `deepl replace {wox:selected_text}` to translate selected text and paste the result directly back in place. A lightweight cursor loading pill is shown during translation and closed before pasting; if auto-paste is unavailable, the translation is copied to your clipboard automatically.

### Guided Hotkey Onboarding

Type `deepl ` (with no search text) to see live status for both one-key shortcuts:

- Shows crisp keycaps when configured, or warning/setup prompts when disabled or missing silent execution.
- Clicking **Set up hotkey** / **Edit** / **Fix** opens Wox's Query Hotkeys editor pre-filled with the silent command so you only need to press your preferred shortcut.
- Includes live animated mini-previews demonstrating both workflows.

### Minimal Centered Inline Translation (`deepl <text>`)

Type `deepl <text>` and press **Enter** to translate manually — nothing is sent to DeepL while you are typing, so you never waste quota on half-typed sentences.

![](assets/translate.png)

- Pure, distraction-free centered layout with zero clutter buttons in the preview.
- Press `Enter` after translation to copy immediately.
- Use `Cmd/Ctrl+Shift+L` (Filters) or inline prefixes (`>ja `, `->ja `, `to:ja `) to override the target language.
- Press `Cmd/Ctrl+Shift+V` to paste to the previous window, or `Cmd/Ctrl+Shift+O` to pop out to the floating window.

### Native-Language Smart Routing

Configure just two languages — **Native language** (default `zh`) and **Preferred foreign language** (default `en-US`):

- Any non-native language translates directly to your native language in a single API call.
- Input already in your native language translates to your preferred foreign language.

### Background Monthly Usage Ring

A compact circular quota ring sits in the top-right corner of both the home and translation views:

- Refreshes automatically in the background every 30 minutes via Wox's `scheduled` lifecycle and renders immediately from persistent local cache (no network delay on open).
- Updates optimistically after each translation and clears automatically if you change your API key.
- Hovering shows exact `used / limit` characters and percentage. On **DeepL API Pro** accounts that return `end_time`, the tooltip also displays days until reset.

### Selection Query, Formality & Plugin Tools

- **Selection Query**: Keeps Wox's standard split layout without auto-translating; defaults to translating inline in Wox and is configurable via **Selection default action** (`inline`, `show`, or `replace`).
- **Formality & Free/Pro Routing**: Automatically routes `:fx` keys to `api-free.deepl.com` and Pro keys to `api.deepl.com`, with optional formality for supported target languages.
- **Plugin Tools & Payloads**: Exposes `translate` and `get_usage` tools and publishes translated text payloads for cross-plugin workflows.

## Keyboard Shortcuts

### Inline mode (`deepl <text>`)

| Shortcut | Action |
| --- | --- |
| `Enter` | Translate (before) / Copy translation (after) / Retry (on error) |
| `Cmd/Ctrl+Shift+L` | Switch target language via Filters |
| `Cmd/Ctrl+Shift+V` | Paste translation to active window |
| `Cmd/Ctrl+Shift+O` | Open translation in floating popup |

### Floating popup (`deepl show`)

| Shortcut | Action |
| --- | --- |
| `Enter` | Copy translation and close popup |
| `Shift+Enter` | Replace selection (paste) and close popup |
| `Esc` | Close popup |

## Getting Started

1. Open plugin settings in Wox (or fill in the setup prompt) and set **DeepL API Key**.
2. Configure **Native language**, **Preferred foreign language**, and optional **Formality** / **Selection default action**.
3. Type `deepl ` and click **Set up hotkey** on either card to enable one-key popup translation or in-place replacement.
4. Or type `deepl <text>` and press `Enter` to translate inline.

## API Key

This plugin requires a DeepL API authentication key.

1. Go to https://www.deepl.com/pro-api
2. Sign up or log in
3. Create an API Free or API Pro subscription
4. Copy your key from the DeepL account API keys page
