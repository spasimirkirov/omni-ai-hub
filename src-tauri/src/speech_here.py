# Started by Omni AI Hub (speech.rs) as a program of its own: python speech_here.py ENGINE DEVICE FOLDER.
# One JSON object a line, in and out: {"check": true}, {"text", "voice", "speed", "format", "language"} or {"recording", "language"};
# the answer has "text" or "error". Sound comes as {"part": base64} after {"part"}, each followed by {"go": bool} from
# the Hub, and {"done": true} at the end.
import base64
import io
import json
import os
import re
import sys

# Libraries print as they like; only answers may go out.
out = os.fdopen(os.dup(1), "w", encoding="utf-8")
os.dup2(2, 1)

import av
import numpy as np
import onnxruntime
import soundfile

engine, device, folder = sys.argv[1:4]
WANTED = {"cpu": "CPUExecutionProvider", "cuda": "CUDAExecutionProvider", "gpu": "WebGpuExecutionProvider"}[device]
PROVIDERS = [WANTED] if device == "cpu" else [WANTED, "CPUExecutionProvider"]
if device == "cuda":
    onnxruntime.preload_dlls()
options = onnxruntime.SessionOptions()
options.log_severity_level = 3


def session(path):
    made = onnxruntime.InferenceSession(path, options, providers=PROVIDERS)
    # Without this it would quietly run on the processor.
    if made.get_providers()[0] != WANTED:
        raise RuntimeError("the graphics card could not be used. Choose another way to run it.")
    return made


def sound(raw, rate):
    """Any recording as one channel at this rate."""
    resampler = av.AudioResampler(format="flt", layout="mono", rate=rate)
    with av.open(io.BytesIO(raw)) as file:
        frames = [part for frame in file.decode(audio=0) for part in resampler.resample(frame)]
    frames += resampler.resample(None)
    return np.concatenate([f.to_ndarray().ravel() for f in frames] or [np.zeros(0, np.float32)])


def written(audio, rate, kind):
    def file(rate, audio, **how):
        place = io.BytesIO()
        soundfile.write(place, audio, rate, **how)
        return place.getvalue()

    # These two come at 24 kHz, as from OpenAI.
    if kind in ("opus", "pcm") and rate != 24000:
        audio, rate = sound(file(rate, audio, format="WAV"), 24000), 24000
    if kind == "pcm":
        return (np.clip(audio, -1, 1) * 32767).astype("<i2").tobytes()
    if kind == "opus":
        return file(rate, audio, format="OGG", subtype="OPUS")
    return file(rate, audio, format=kind.upper())


def mp3(parts):
    """One encoder for all of them, so that there is no gap between two."""
    coder = None
    for audio, rate in parts:
        if not coder:
            coder = av.CodecContext.create("libmp3lame", "w")
            coder.sample_rate, coder.format, coder.layout, coder.bit_rate = rate, "fltp", "mono", 96000
        frame = av.AudioFrame.from_ndarray(np.ascontiguousarray(audio, np.float32)[None], format="fltp", layout="mono")
        frame.sample_rate = rate
        yield b"".join(map(bytes, coder.encode(frame)))
    if coder:
        yield b"".join(map(bytes, coder.encode(None)))


def files(parts, kind):
    """These two can be heard from their first part; the others are made whole."""
    if kind == "mp3":
        yield from mp3(parts)
    elif kind == "pcm":
        yield from (written(audio, rate, kind) for audio, rate in parts)
    elif parts := list(parts):
        yield written(np.concatenate([audio for audio, _ in parts]), parts[0][1], kind)


if engine == "kokoro":
    from kokoro_onnx import Kokoro

    kokoro = Kokoro.from_session(session(f"{folder}/kokoro-v1.0.onnx"), f"{folder}/voices-v1.0.bin")
    LANGUAGES = {"a": "en-us", "b": "en-gb", "e": "es", "f": "fr-fr", "h": "hi", "i": "it", "p": "pt-br"}

    def sentences(text):
        """Short ones stay together: alone they sound hurried."""
        found = []
        for part in re.split(r"(?<=[.!?…।])\s+", text.strip()):
            if found and len(found[-1]) < 40:
                found[-1] += " " + part
            else:
                found.append(part)
        return found

    def speak(text, voice, speed, _):
        for n, part in enumerate(sentences(text)):
            audio, rate = kokoro.create(part, voice=voice, speed=speed, lang=LANGUAGES[voice[0]])
            yield (np.concatenate([np.zeros(int(rate * 0.25 / speed), np.float32), audio]) if n else audio), rate

elif engine == "piper":
    from piper_tts import PiperVoice, SynthesisConfig

    loaded = {}

    def speak(text, voice, speed, _):
        if voice not in loaded:
            while len(loaded) > 2:
                loaded.pop(next(iter(loaded)))
            made = PiperVoice.load(f"{folder}/{voice}.onnx")
            if device != "cpu":
                made.session = session(f"{folder}/{voice}.onnx")
            loaded[voice] = made
        voice = loaded[voice]
        for part in voice.synthesize(text, SynthesisConfig(length_scale=(voice.config.length_scale or 1.0) / speed)):
            yield part.audio_float_array, part.sample_rate

elif engine == "supertonic":
    from supertonic.core import Supertonic
    from supertonic.loader import load_configs, load_text_processor, load_voice_style_from_name
    from supertonic.utils import chunk_text

    letters = load_text_processor(folder)
    parts = ("duration_predictor", "text_encoder", "vector_estimator", "vocoder")
    tonic = Supertonic(load_configs(folder), letters, *(session(f"{folder}/onnx/{name}.onnx") for name in parts))

    def speak(text, voice, speed, language):
        style = load_voice_style_from_name(folder, voice)
        # A letter it does not know would stop the whole text.
        for letter in letters.validate_text(text)[1]:
            text = text.replace(letter, " ")
        # The first sentences alone, so that they are heard soon. Korean and Japanese need shorter parts.
        size = 120 if language in ("ko", "ja") else 300
        first, *rest = chunk_text("".join(c if ord(c) < 0x10000 else " " for c in text), 100) or [""]
        said = [part for part in (first, *(chunk_text(" ".join(rest), size) if rest else [])) if any(c.isalnum() for c in part)]
        for n, part in enumerate(said):
            audio, length = tonic([part], style, 8, min(2.0, max(0.7, 1.05 * speed)), language or "na")
            audio = audio[0][: int(length[0] * tonic.sample_rate)]
            yield (np.concatenate([np.zeros(int(tonic.sample_rate * 0.3), np.float32), audio]) if n else audio), tonic.sample_rate

else:
    import onnx_asr

    size = "int8" if device == "cpu" else "fp16"
    if device != "cpu":
        session(f"{folder}/nemo128.onnx" if engine == "parakeet" else f"{folder}/onnx/decoder_model_merged_fp16.onnx")
    name = {"parakeet": "nemo-parakeet-tdt-0.6b-v3", "whisper": "onnx-community/whisper-large-v3-turbo"}[engine]
    model = onnx_asr.load_model(name, folder, quantization=size, providers=PROVIDERS, sess_options=options)
    RATE = 16000
    # Without a second of silence around it Parakeet often mistakes the first word, or the language.
    SILENCE = np.zeros(RATE if engine == "parakeet" else 0, np.float32)

    def pieces(audio):
        """A long recording is cut where it is most quiet, after 20 to 30 seconds."""
        while len(audio) > 30 * RATE:
            step = RATE // 5
            part = np.abs(audio[20 * RATE : 30 * RATE]).reshape(-1, step).mean(axis=1)
            cut = 20 * RATE + int(part.argmin()) * step + step // 2
            yield audio[:cut]
            audio = audio[cut:]
        yield np.pad(audio, (0, max(0, RATE // 2 - len(audio))))

    def hear(audio, language=""):
        how = {"language": language.split("-")[0]} if language and engine == "whisper" else {}
        parts = (np.concatenate([SILENCE, p, SILENCE]) for p in pieces(audio))
        text = " ".join(filter(None, (model.recognize(p, sample_rate=RATE, **how).strip() for p in parts)))
        # Quiet noise is heard as ".".
        return text if any(c.isalnum() for c in text) else ""


def say(what):
    print(json.dumps(what), file=out, flush=True)


def answer(ask):
    if ask.get("check"):
        if engine in ("parakeet", "whisper"):
            hear(np.zeros(16000, np.float32))
        return {"ok": True}
    if "recording" in ask:
        try:
            recording = sound(base64.b64decode(ask["recording"]), RATE)
        except (av.FFmpegError, IndexError):
            raise ValueError("this recording could not be read") from None
        return {"text": hear(recording, ask["language"])}
    made = False
    for part in files(speak(ask["text"], ask["voice"], ask["speed"], ask.get("language", "")), ask["format"]):
        if part:
            made = True
            say({"part": base64.b64encode(part).decode()})
            if not json.loads(sys.stdin.buffer.readline() or "{}").get("go"):
                break
    if not made:
        raise ValueError("there is nothing to say in this text")
    return {"done": True}


while line := sys.stdin.buffer.readline():
    try:
        said = answer(json.loads(line))
    except Exception as error:
        said = {"error": str(error) or type(error).__name__}
    say(said)
