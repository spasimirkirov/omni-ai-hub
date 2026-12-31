# Talking with your models

In the **Playground**, under the message of a chat:

- **Dictate**: records until you press Stop, and writes what you said into the message. Nothing is sent before you press Send.
- **Read aloud**: the answer is spoken sentence by sentence while it is still being written. Code and addresses are left out.
- **Talk, hands free**: just speak. When you stop, what you said is sent, and the answer is read aloud. Speak over it and it
  goes silent. Questions with a Yes and a No are always answered with a click, never by voice.

It uses the models chosen under **Hearing** and **Voice**; both may be local.

What is sent: only the speech goes to the hearing model you chose. Whether somebody speaks is decided on this computer
([Silero VAD](https://github.com/snakers4/silero-vad)), so silence is sent nowhere. Recordings are not saved. The microphone turns
off when you leave the page or hide the window.

With loudspeakers the Hub removes its own voice from the microphone as well as the system can. If it still interrupts itself, use
headphones.

## On this computer

**Providers**, "Voices and hearing on this computer". Press **Download and add**; after that they work without internet, and
nothing you say or hear leaves the computer.

| | Does | Languages | Download |
|---|---|---|---|
| **Pocket TTS** | comes with the Hub: 23 small natural voices, each the same person in every language; the quickest on the processor | 7: English, French, German, Portuguese, Italian, Spanish, Dutch | 0.25 GB a language: English at the first start, the others when they are first used |
| **Kokoro** | natural voices | English, Spanish, French, Italian, Portuguese, Hindi, Japanese, Chinese | 0.35 GB |
| **Piper** | light, very quick voices | many, Bulgarian too | about 60 MB a voice, when it is first used |
| **Supertonic** | ten natural voices, each the same person in every language; quick without a graphics card | 31, Bulgarian too, not Chinese | 0.4 GB |
| **MOSS** | nine voices, and [your own](#a-voice-of-your-own), each the same person in every language | 20, also Chinese, Japanese, Korean and Arabic; not Bulgarian | 0.75 GB |
| **Kitten** | 73 voices, eleven of them characters: a grandmother, an officer, a blues singer, a sports announcer; quick without a graphics card | 16: English, German, Spanish, Italian, Portuguese, Russian, French, Hindi, Danish, Finnish, Japanese, Korean, Dutch, Swedish, Swahili, Turkish | 0.15 GB |
| **Parakeet** | understands speech, very quick | 25 European, Bulgarian too; it finds out which | 0.66 GB, for a graphics card 1.5 GB |
| **Whisper** | understands speech; the one to begin with | nearly 100; say which one on its page | 0.6 GB (1.1 GB on Linux and Mac) |
| **Cohere Nano** | understands speech, the lightest | 14: Arabic, German, Greek, English, Spanish, French, Italian, Japanese, Korean, Dutch, Polish, Portuguese, Vietnamese, Chinese | 0.55 GB |

**Pocket TTS steps in.** When the voice in use fails, Pocket TTS speaks: it is light (about 340 MB of memory, no graphics card) and begins at
once. The Hub gets it by itself at its first start, with English. For a language that is not downloaded, or that it does not speak, such as
Bulgarian, **Piper** speaks, if it is on and has a voice for it here; the Hub downloads nothing in the middle of a talk. To have another
language of Pocket TTS ready, download it on its page. Under **If it fails** you can choose another model to be asked before them.
To have no such spare, turn both off. Who deletes Pocket TTS does not get it again.

**The voices** of each are listed on its page under Providers: gender, licence, size, and **Listen**, which first downloads a voice
that is not here. For Pocket TTS and Piper tick the voices you want, or all with the box on top, and press **Download selected** or
**Delete selected**.

What they run on is chosen on the same page, and Python and the libraries for it are downloaded too. Whisper (on Windows) and Cohere Nano
begin on the graphics card, the others on the processor. None changes its place by itself unless you choose **Automatic**.

| Runs on | For |
|---|---|
| **Processor** | every computer. Leaves the graphics card to other models |
| **NVIDIA (CUDA)** | NVIDIA cards on Windows and Linux. About 0.8 GB more |
| **Any graphics card** | AMD, Intel and NVIDIA, through WebGPU: Direct3D 12 on Windows, Vulkan on Linux. Whisper on Windows ([whisper.cpp](https://github.com/ggml-org/whisper.cpp)) and Cohere Nano ([transcribe.cpp](https://github.com/handy-computer/transcribe.cpp)) use Vulkan |
| **Automatic** | the graphics card, and the processor while a picture or a video is made or the card is full |

On the processor they use four threads and let games and other programs go first. The number of threads, and after how many idle
minutes they leave the memory, are under **Hardware Usage**.

On a Mac they run on the processor. A new choice is tried before it is kept: when it does not work, the old one stays.

Measured on one computer (Ryzen 7 9800X3D, RTX 5080), once started. The time is for one short sentence, or for a recording of about ten seconds:

| | Processor | NVIDIA (CUDA) | Held on the card |
|---|---|---|---|
| Pocket TTS, until it begins to speak | 0.1 s | runs only on the processor | |
| Kokoro | 0.25 s | 0.08 s | 1.0 GB |
| Supertonic | 0.27 s | 0.07 s | 1.1 GB |
| Kitten | 0.5 s | 0.04 s | 0.5 GB |
| MOSS, a whole sentence | 0.8 s | 0.8 s | 2.9 GB |
| Parakeet | 0.17 s | 0.12 s | 2.5 GB |
| Whisper | not measured with whisper.cpp | 0.1 s, through Vulkan | 0.8 GB |

Cohere Nano and Piper are not measured here yet.

- The Hub sees in which language a text is and takes a voice that speaks it. Under **Voice** you can say whose voice each language
  gets. When the model in use does not speak a language (Kokoro and Bulgarian), the one under "If it fails" speaks, if it can.
- Supertonic reads long dates and numbers in Bulgarian badly (30.12.2026): write them in words. Its licence (OpenRAIL-M)
  forbids harmful uses, such as posing as a real person without their consent.
- Sound comes as mp3, wav, opus, flac or pcm, not as aac. Speed is from 0.5 to 2.
- For a program that talks live: ask for mp3 or pcm (24 kHz, 16 bit, one channel) and play while you read. The first sentence
  arrives while the others are still being made. The other formats come whole. To interrupt, close the connection: the voice stops
  after the sentence it is making and stays ready.
- MOSS sometimes says the first word of a sentence unclearly, mostly in Portuguese and Chinese.
- Hearing takes any usual recording and answers with text or json, without times (no srt or vtt). A long one is heard in parts.
- They stay in memory for the next question and leave it after 10 idle minutes, or sooner when a picture, a video or a big model needs the card.
- [Pocket TTS](https://github.com/kyutai-labs/pocket-tts) is made by Kyutai: the program is MIT, the models are
  [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). Of its voices the Hub offers those that are free for any use
  ([where they come from](https://huggingface.co/kyutai/tts-voices): VCTK, Alba MacKenna and CML-TTS under CC BY 4.0, the others CC0). It does not copy voices here.
- Voices of Piper have different licences. "Not for commercial use" and "licence unclear" are written beside their names, as
  their makers' pages say it.

## A voice of your own

On the page of **MOSS** under Providers, "Your own voices": record some seconds or choose a file, give it a name, and say that the voice
is yours or that its owner agrees. It speaks all 20 languages of MOSS. The recording is not kept, only what the model needs of it, on
this computer. A program can [do the same](connect.md#a-voice-from-a-recording) for its own characters; you do not see its voices in
your lists, nor do other programs.
