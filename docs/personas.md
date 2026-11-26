# Personas (30 Rock)

User stories use first names from **30 Rock** as stand-ins for who cares about each feature. Names are flavor for readability—not endorsements of character behavior.

| Persona | Typical need in UIE stories |
|---------|------------------------------|
| **Liz** | Maintainer turning a quirky script into a real engine; wires runtime and loaders. |
| **Jack** | Wants one scalable platform and clean handoffs from “demo” to “model.” |
| **Kenneth** | Eager to learn; needs simple, dependable building blocks (tensors, tiny models). |
| **Pete** | Producer mindset—things must run on ordinary hardware, on schedule. |
| **Frank** | Comfortable with weird graphs and half-finished compilers. |
| **Toofer** | Cares that every operation has a precise name and shape. |
| **Tracy** | Wants a flashy demo that proves the engine “does something.” |
| **Jenna** | Cares about the visible output (images, scores) more than internals. |

## Story → persona map

| Story | Personas | Perspective |
|-------|----------|-------------|
| [US-001](./stories/001-why-uie.md) | Liz, Jack | Why the repo exists and who wants a unified engine. |
| [US-002](./stories/002-tensors.md) | Kenneth | Learning how data is stored. |
| [US-003](./stories/003-backends-cpu.md) | Pete | Default CPU path for everyone’s machine. |
| [US-004](./stories/004-runtime-sessions.md) | Liz | Orchestrating a run with named tensors. |
| [US-005](./stories/005-execution-plans.md) | Frank | Ordered op lists / future graph compiler. |
| [US-006](./stories/006-operations.md) | Toofer | Op kinds, labels, and validation detail. |
| [US-007](./stories/007-models-loaders.md) | Jack, Liz | Loading files from disk; integrating formats. |
| [US-008](./stories/008-spiro-demo.md) | Tracy, Jenna | Visual Spirograph demo and JPEG output. |
| [US-009](./stories/009-onnx-mnist.md) | Liz, Kenneth | Small MNIST model to learn real inference. |
| [US-010](./stories/010-llm-text-completions.md) | Liz | Chatbot / LLM completions on UIE. |
| [US-011](./stories/011-judge-system-one-models.md) | Jack, Toofer | Judge and system-one quality passes. |
| [US-012](./stories/012-diffusion-text-to-image.md) | Tracy, Jenna | Text-to-image diffusion. |
| [US-013](./stories/013-speech-to-text.md) | Kenneth, Pete | Speech-to-text on device. |
| [US-014](./stories/014-text-to-speech.md) | Jenna, Kenneth | Spoken output from text. |
| [US-015](./stories/015-modality-catalog.md) | Liz, Jack | Modality map and planning hub. |
| [US-016](./stories/016-image-to-text.md) | Frank | Captioning and image→text. |
| [US-017](./stories/017-multimodal-text-image-to-text.md) | Liz | Image+text chat (VLM). |
| [US-018](./stories/018-audio-to-audio.md) | Pete | Audio enhancement / conversion. |
| [US-019](./stories/019-image-to-image.md) | Tracy | Img2img and inpainting. |
| [US-037](./stories/037-kept-completion-context.md) | Liz, Pete | Keep one GGUF context across turns on a small machine. |
| [US-038](./stories/038-connection-state-budget.md) | Pete, Liz | The serve path uses the same context budget and releases it when the client leaves. |

When adding a story, pick one or more personas from the table (or justify a new name in this file).