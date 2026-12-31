# Notes, December 2026

Each finding is marked **seen** (read at the source), **reported** (someone else says so, not checked) or **guess**.

## What goes wrong today

- **AI coding of text skews the percentages.** Used directly, even labels that are 80 to 90% accurate give biased estimates and invalid confidence intervals. In one test (77.6% accurate labels) the plain estimate's 95% interval held the truth 0.6% of the time. Adding 100 human-coded items, chosen at random, brought that to 96.2%. *Seen:* [Egami et al., NeurIPS 2023](https://arxiv.org/html/2306.04746v3), abstract and table 3.
- **Chat tools paraphrase or invent quotations.** *Reported:* [Nesta on NotebookLM](https://www.nesta.org.uk/blog/six-reasons-why-human-led-qualitative-research-is-safe-from-ai-for-now/), and a [comparison of models on interview coding](https://acta.uni-obuda.hu/Sterczl_CsiszarikKocsir_159.pdf).
- **Chat models read a p-value as yes or no**, and prompting doesn't cure it. *Reported:* [Cambridge, "Artificial intelligence and dichotomania"](https://www.cambridge.org/core/product/0421D2310727D73FAB47069FD1620AA1/core-reader).
- **Model and human coders agree less than two humans do**, most of all on short answers. *Reported:* [Soria 2026](https://ideas.repec.org/p/osf/socarx/85kyd_v1.html), [von der Heyde et al. 2025](https://arxiv.org/pdf/2506.14634v3).
- **Client data can't go just anywhere.** Industry guidance is that client data belongs to the client, and that agencies should disclose the AI platforms they use. *Reported:* [MRS and ESOMAR](https://www.mrs.org.uk/pdf/MRS%20and%20Esomar%20Client%20Data%20AI%20Statement%20for%20ISSUE.pdf).
- **Bots and pasted answers in online samples.** *Reported:* [NORC review, 2026](https://www.norc.org/content/dam/norc-org/pdf2026/cpss-research-brief-fraud-lit-review.pdf).
- Cleaning, open-end coding and rebuilding reports are where the hours go. *Reported by a vendor:* [Attest](https://www.askattest.com/blog/articles/how-to-automate-survey-analysis-and-reporting). No independent measurement found.

## Standards the output has to meet

- **Weighted tests** use the effective base, (Σw)² / Σw², with overlap between columns allowed for and df = e1 + e2 − e0 − 2. *Seen:* [Unicom Reporter manual](https://support.unicomsi.com/manuals/intelligence/75/Desktop%20User%20Guides/ReporterStats.025.17.html) (rules read; its formulas are images), [Forsta](https://forstavisualizations.zendesk.com/hc/en-us/articles/4410193543963-How-Is-a-Significance-Test-with-an-Effective-Base-Calculated), [Infotools](https://support.infotools.com/hc/en-us/articles/4402031192985-Statistical-Significance-Tests).
- **Disclosure** (AAPOR Code, section III, revised June 2026): sponsor, dates, mode, sample source and whether it is a probability sample, question wording, weighting, quality checks and exclusions, how text was coded, coder agreement, which AI did what and how a person checked it. For non-probability samples, margins of error must not be given without a stated model. *Seen:* [AAPOR](https://aapor.org/standards-and-ethics/disclosure-standards/).

## What real files look like

From three open survey files (CC BY 4.0): [legumes, Bonn](https://doi.org/10.60507/FK2/TAHX4J), 1,998 × 768; [neighbours](https://zenodo.org/records/14650830), 2,008 × 200; [SINFONICA](https://zenodo.org/records/14394129), 4,472 × 84. *Seen.*

- None declares its multiple-response sets. They have to be found from names (`Q77__3`, `V05_V05A`) and labels (`[Option] Question`, `Question_option`).
- "Not answered" and "no information" are ordinary codes (−9, −1) that nobody marked as missing. Averaging them in gives nonsense.
- Text columns are often codes in disguise: `2;3;4;5`.
- Sliders run from 1 to 101 with labels on the ends only.
- Answers come in German, Dutch, Italian and more, with labels in English or not.

## Nepali speech, December 2026

- [IndicConformer in ONNX form](https://huggingface.co/OpenVoiceOS-Model-Exports/ai4bharat-indicconformer-ne-onnx), MIT, runs in [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) once its description is added to the file. On 100 clips of the FLEURS test set without digits: 25.8% of words wrong in full, 29.2% for the small one, about 31 times faster than real time on an M4. *Measured.*
- It gives no confidence for its words, so none are shown. *Measured.*
- Speakers: pyannote segmentation 3.0 with CAM++ voice prints. On 12 conversations glued together from FLEURS, told how many people there are, the count was right in all 12 and no speech of the nine man-and-woman pairs went to the wrong person. Two of the three with three people had 19.5% and 28.9% of the speech on the wrong person. A WeSpeaker ResNet34 did about as well at half the speed. *Measured, on clean read speech only.*
- Corrections by a language model, 60 clips the prompt wasn't written on: 28.5% to 25.1% with `gpt-oss-120b` (23 better, 8 worse) and the same with `qwen-3.8-27b` (24 better, 15 worse). An earlier prompt made more lines worse than better with `gpt-oss-120b`. *Measured.*
- [ngo-nepali-asr-v2](https://huggingface.co/nepalgetonline/ngo-nepali-asr-v2) is aimed at the same work. *Seen, not tried.*
