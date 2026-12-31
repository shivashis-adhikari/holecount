<img src="brand/icon.svg" width="96" alt="">

# holecount

Drop in interview recordings and a survey file. Get transcripts, themes, tables and a report you can check line by line.

I built it for people who do key informant interviews in Nepali. The usual routine there is a week of typing out audio, a spreadsheet of quotes, SPSS for the survey, and Word for the rest. This does the whole thing in one window, and asks before each step.

![the chat](docs/chat.png)

## Get it

[Releases](https://github.com/shivashis-adhikari/holecount/releases) has a dmg for Mac (`aarch64` is Apple silicon, `x64` is Intel), an exe for Windows, and a deb and AppImage for Linux.

I haven't paid Apple or Microsoft to sign them, so both will complain the first time. On a Mac, try to open it, then go to System Settings > Privacy & Security > Open Anyway. On Windows, More info > Run anyway.

I've only used it on an Apple silicon Mac. The others are built and tested by GitHub's machines, and nobody has clicked through them yet.

## What happens to a recording

1. You drop in an m4a (or mp3, wav, whatever the phone made) and say how many people are talking.
2. It works out who speaks when and writes down the Nepali. This runs on your computer. The audio never leaves it.
3. A language model you pick reads the transcript and suggests fixes for misheard words. You see each one as a diff and take it or don't. It can translate to English too.
4. You read it through. Click a time to hear that line.
5. It finds themes, you change the ones that are off, it marks every passage twice and compares.
6. You get a grid of who said what, and a report with the quotes in it.

There's a switch in the corner, "Ask me first" or "Just do it". The second one runs all six and stops at the report.

You can also type a question. "What do people say about medicine?" comes back as a few sentences, each with the passages it rests on. If the passages don't back a sentence up, you don't see it. That includes numbers: "eight thousand rupees" only gets through if somebody said आठ हजार.

## The survey half

Reads SPSS, Excel and CSV. Makes cross-tabs with significance letters, weights to known shares, flags copied and rushed answers, codes open questions into themes, and tells you whether two answers go together. Exports to Word, PowerPoint, Excel and back to SPSS.

The arithmetic is written from scratch, so it's checked against SciPy and statsmodels: 17,620 random cases, 0 differ (`scripts/check-stats.py`).

## Why you can trust the numbers

The model never types a survey figure. It points at something the engine counted, and the engine puts the number in. Quotes work the same way: the model says which passage, and code copies the words out. A sentence that makes up a figure, claims a cause, or swaps two groups gets thrown away and replaced by the plain computed one.

If you tag a random sample yourself, the survey's theme shares are corrected by it and get an interval that includes the coding error.

Everything ever sent to a model is in Settings, under Log.

## How good is the Nepali?

Decent, and you still have to read it.

| | |
|---|---|
| Words wrong, 100 clips from Google's FLEURS set | 25.8% |
| Same clips, small model | 29.2% |
| Words wrong before and after the language model, 60 other clips | 28.5% → 25.1% |
| Speakers told apart, 9 made-up two-person interviews | all correct |
| Same, 3 made-up three-person interviews | 7%, 20% and 29% of the speech on the wrong person |
| Speed on an M4 MacBook, all of it | 72 seconds of audio in 12 |

A good share of the "wrong" words are spelling variants (बयालिस / बयालीस), but plenty are just wrong. FLEURS is people reading clean sentences into a microphone. I haven't measured it on a real interview with a rooster in the background, and I'd expect worse. The made-up interviews are FLEURS clips glued together, each a man and a woman when there are two people. Three people is hard when two of them sound alike, so tell it how many there are.

The language model made some lines worse as well (8 of 60 with `gpt-oss-120b`, against 23 better). That's why it only suggests.

Translate after you've fixed the Nepali, not before. In my test recording a line about carrying a pregnant woman in a basket came out garbled, and the English said the baby was born in the water.

## What it can't do

- Tell you which words it was unsure of. The speech model doesn't say.
- Record. Use your phone.
- Read AMR, 3GP or WMA files unless `ffmpeg` is installed.
- Scanned PDFs. Run OCR first.
- Regression. Export to SPSS or R.
- Two people working in one project at the same time.

The first transcription downloads the speech model, 516 MB, once. After that it works offline, except for whatever you ask a language model.

## Language models

You need a key for fixes, translation, themes and questions. It takes Anthropic, OpenAI, Gemini, OpenRouter, a handful of others, or anything that speaks the OpenAI format. Ollama and LM Studio work without a key, and then nothing leaves the machine at all. Keys go in the system keychain.

Without one you still get transcripts, tables, tests and a report of computed findings.

## Building it

Rust, Node 24 and [what Tauri needs](https://tauri.app/start/prerequisites/). The first build fetches the sherpa-onnx libraries.

```bash
npm install
npm run dev
npm test
npm run pack    # installer, ends up in target/release/bundle
```

For the interface in a browser, `npm run serve -- /tmp/holecount-dev` in one terminal and `npm run vite` in another.

```
engine/      all the work, no interface. speech.rs and talk.rs are the recordings
src/         the interface. next.ts decides what the chat asks
src-tauri/   window, menus, keychain, the example project
scripts/     checks against SciPy and pyreadstat
docs/        the rules the engine keeps, and notes with sources
```

It's Tauri and Rust, not Electron.

## Not mine

- Nepali speech: [IndicConformer](https://huggingface.co/OpenVoiceOS-Model-Exports/ai4bharat-indicconformer-ne-onnx) by AI4Bharat, MIT
- Everything that isn't Nepali: Whisper large-v3-turbo by OpenAI, MIT
- Who speaks when: pyannote segmentation 3.0 (MIT) and CAM++ from 3D-Speaker (Apache 2.0)
- Running them: [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx), Apache 2.0

The interviews and the survey in the example project are made up.

## Licence

[Apache 2.0](LICENSE). Copyright 2026 Shivashis Adhikari.
