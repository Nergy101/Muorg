---
title: Ugh, AI?
description: Muorg's optional, local-only, experimental on-device AI — the tiny Needle and Whistle models, what they do, and how to turn them off.
---

Yes, there is AI in Muorg. It is **optional**, **local-only**, and **largely experimental** — and it is off by default. This page explains what it actually is.

## What it is

The desktop app can run two very small AI models **on your own device**, inside the app, through a WebAssembly engine (Cactus). The model files are downloaded once on first use and cached locally; after that, inference happens entirely on your machine. **No chat text, library data or audio ever leaves your device for AI purposes** — the only network traffic is the one-time model download from HuggingFace.

| Model | Size | What it does |
| ----- | ---- | ------------ |
| **Needle** (~35 MB) | chat | The "Muork" assistant chat window — answers questions and controls the app using your library |
| **Whistle** (~17 MB) | speech-to-text | Dictation mic on text inputs — speak instead of typing (not available in Linux desktop builds) |

## How to turn it on (and off)

1. **Settings → Labs → "Enable AI features"** — the master switch. Everything AI is hidden until this is on.
2. Enable **Needle** and/or **Whistle** individually. The first use downloads the model file with a progress bar; the file is cached on the device and can be removed again by toggling the model off.

Closing the chat window clears the conversation; the next open starts fresh.

:::caution Experimental
"Labs" means experimental: features can change, break or disappear between releases, and the small on-device models are not always accurate. Treat answers as suggestions, not facts — verify anything important against your actual library.
:::

## The chat window (Needle)

With Needle enabled, a robot button appears in the top bar. Clicking it opens the **Muork** chat window — a small draggable panel that talks to your library through tool calls (play, queue, shuffle, open views) rather than a generic chatbot.

When the chat opens fresh, it offers starter chips built from your own library plus fixed commands, for example:

- `Play "<track>" by <artist>` · `Play the album "<album>"` · `Play everything by <artist>`
- `Open the playlist "<name>"` · `Play some <genre>`
- `Shuffle my library` · `Open the queue` · `Open settings` · `Pause` · `Next track`

An example exchange:

```text
You:      Play some jazz
Muork:    Playing 24 jazz tracks, shuffled.
          [queue opened]
You:      Skip to the next one
Muork:    Next track: "Blue in Green" — Miles Davis
```

```text
You:      Open the playlist "Late Night Coding"
Muork:    Opening "Late Night Coding" (31 tracks).
```

Typical uses: "what's my most played artist this month?", "find tracks missing artwork", "add this album to a playlist" — the assistant can read your library and reports and act on them.
