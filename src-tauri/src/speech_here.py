# Started by Omni AI Hub (speech.rs) as a program of its own: python speech_here.py ENGINE DEVICE FOLDER THREADS.
# One JSON object a line, in and out: {"check": true}, {"text", "voice", "speed", "format", "language"} or {"recording", "language"};
# the answer has "text" or "error". Sound comes as {"part": base64} after {"part"}, each followed by {"go": bool} from
# the Hub, and {"done": true} at the end.
import base64
import ctypes
import glob
import io
import json
import os
import re
import sys
import types
from fractions import Fraction

# Libraries print as they like; only answers may go out.
out = os.fdopen(os.dup(1), "w", encoding="utf-8")
os.dup2(2, 1)

import av
import av.filter
import numpy as np
import soundfile

engine, device, folder = sys.argv[1:4]
# More threads than some four are not faster here, and only make the computer loud.
THREADS = max(1, min(int(sys.argv[4]), os.cpu_count() or 1))
if device == "cpu":
    # Games and everything else go first. What this starts gets the same.
    if os.name == "nt":
        kernel = ctypes.WinDLL("kernel32")
        kernel.GetCurrentProcess.restype = ctypes.c_void_p
        kernel.SetPriorityClass(ctypes.c_void_p(kernel.GetCurrentProcess()), 0x4000)
    else:
        os.nice(5)
# Whisper runs in whisper.cpp where there is a build of it (speech.rs), Cohere in transcribe.cpp, everything else on ONNX Runtime.
CPP = next(iter(glob.glob(f"{glob.escape(folder)}/whisper-cpp-{'cpu' if device == 'cpu' else 'vulkan'}*/**/whisper-server.exe", recursive=True)), "") if engine == "whisper" else ""

if not CPP and engine not in ("cohere-nano", "pocket"):
    import onnxruntime

    WANTED = {"cpu": "CPUExecutionProvider", "cuda": "CUDAExecutionProvider", "gpu": "WebGpuExecutionProvider"}[device]
    # Sound has one dimension. Without this cuDNN is some thirty times slower with Supertonic than it can be.
    SETTINGS = {"cudnn_conv1d_pad_to_nc1d": "1"} if device == "cuda" else {}
    PROVIDERS = [WANTED] if device == "cpu" else [(WANTED, SETTINGS), "CPUExecutionProvider"]
    options = onnxruntime.SessionOptions()
    options.log_severity_level = 3
    if device == "cpu":
        # Threads that spin while they wait would keep the processor busy for nothing.
        options.intra_op_num_threads = THREADS
        options.add_session_config_entry("session.intra_op.allow_spinning", "0")
    if device == "cuda":
        onnxruntime.preload_dlls()
        # It takes memory of the card by doubling and keeps all of it: gigabytes for a small model. So it takes what it
        # needs, and gives back what is left over after each run. MOSS grows with every sound, which costs more that way.
        if engine != "moss":
            SETTINGS["arena_extend_strategy"] = "kSameAsRequested"
        LEAN = onnxruntime.RunOptions()
        LEAN.add_run_config_entry("memory.enable_memory_arena_shrinkage", "gpu:0")


def lean(made):
    """This session gives back what it does not need. The libraries have no place for these options of a run."""
    if device == "cuda" and engine != "moss":
        run, bound = made.run, made.run_with_iobinding
        made.run = lambda names, given, how=None: run(names, given, how or LEAN)
        made.run_with_iobinding = lambda binding, how=None: bound(binding, how or LEAN)
    return made


def session(path):
    made = onnxruntime.InferenceSession(path, options, providers=PROVIDERS)
    # Without this it would quietly run on the processor.
    if made.get_providers()[0] != WANTED:
        raise RuntimeError("the graphics card could not be used. Choose another way to run it.")
    return lean(made)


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


def slower(parts, speed, rate):
    """The model has no speed of its own; the height of the voice stays."""
    graph = av.filter.Graph()
    source = graph.add_abuffer(sample_rate=rate, format="flt", layout="mono", time_base=Fraction(1, rate))
    change, sink = graph.add("atempo", str(speed)), graph.add("abuffersink")
    source.link_to(change)
    change.link_to(sink)
    graph.configure()

    def ready():
        while True:
            try:
                yield graph.pull().to_ndarray().ravel().astype(np.float32), rate
            except (av.BlockingIOError, av.EOFError):
                return

    at = 0
    for audio, _ in parts:
        frame = av.AudioFrame.from_ndarray(audio[None], format="flt", layout="mono")
        frame.sample_rate, frame.pts, frame.time_base = rate, at, Fraction(1, rate)
        at += len(audio)
        graph.push(frame)
        yield from ready()
    graph.push(None)
    yield from ready()


def sentences(text):
    """Short ones stay together: alone they sound hurried."""
    found = []
    for part in re.split(r"(?<=[.!?…।])\s+|(?<=[。！？])", text.strip()):
        if found and len(found[-1]) < (12 if re.search(r"[\u3040-\u30ff\u3400-\u9fff]", found[-1]) else 40):
            found[-1] += " " + part
        elif part.strip():
            found.append(part)
    return found


def without_openjtalk():
    """misaki.ja asks for it at the start, and uses it only for a way of reading that is not used here."""
    sys.modules.setdefault("pyopenjtalk", types.ModuleType("pyopenjtalk"))


if engine == "kokoro":
    from kokoro_onnx import Kokoro

    kokoro = Kokoro.from_session(session(f"{folder}/kokoro-v1.0.onnx"), f"{folder}/voices-v1.0.bin")
    LANGUAGES = {"a": "en-us", "b": "en-gb", "e": "es", "f": "fr-fr", "h": "hi", "i": "it", "p": "pt-br"}

    readers = {}

    def reader(kind):
        """The usual one cannot read these letters."""
        if kind not in readers:
            if kind == "j":
                without_openjtalk()
                from misaki import ja

                readers[kind] = ja.JAG2P()
            else:
                from misaki import zh

                readers[kind] = zh.ZHG2P()
        return readers[kind]

    def speak(text, voice, speed, _):
        for n, part in enumerate(sentences(text)):
            if voice[0] in "jz":
                audio, rate = kokoro.create(reader(voice[0])(part)[0], voice=voice, speed=speed, is_phonemes=True)
            else:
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

elif engine == "kitten":
    without_openjtalk()
    from kittenml.kittentts2_tiny.frontend import G2PResult, front_end, phonemize_v2

    with open(f"{folder}/config.json", encoding="utf-8") as file:
        speakers = json.load(file)["voices"]
    with open(f"{folder}/vocab.json", encoding="utf-8") as file:
        signs = json.load(file)
    kitten, packs = session(f"{folder}/kitten_tts_2_mini.onnx"), {}

    def one_part(sounds, language, voice, speed, begins):
        ids = [0, *(signs.get(c, signs[","]) for c in sounds), 10, 0]
        if language not in packs:
            packs[language] = np.load(f"{folder}/voices_{language}.npz")
        style = packs[language][voice]
        audio, lasts = kitten.run(None, {"input_ids": np.array([ids], np.int64), "style": style[min(len(ids) - 1, len(style) - 1)][None].astype(np.float32), "speed": np.array([speed], np.float32)})
        audio, lasts = np.clip(audio.ravel().astype(np.float32), -1, 1), lasts.ravel()
        # The silence before all but the first part, and the sound of the sign for the end.
        one = max(1, round(len(audio) / max(int(lasts.sum()), 1)))
        before, after = 0 if begins else max(0, int(lasts[0]) - 1) * one, max(0, int(lasts[-1]) - 1) * one
        if before + after + one < len(audio):
            audio = audio[before : len(audio) - after]
        audio, soft = audio.copy(), min(120, len(audio) // 8)
        if soft:
            audio[:soft] *= np.linspace(0, 1, soft, dtype=np.float32)
            audio[-soft:] *= np.linspace(1, 0, soft, dtype=np.float32)
        return audio

    def speak(text, voice, speed, language):
        language = language or next(l for l, some in speakers.items() if any(v["key"] == voice for v in some))
        reads = phonemize_v2.get_g2p(language)

        def sounds(text):
            made = phonemize_v2.phonemize_lang(reads, text, language)
            return G2PResult(text, "".join(c for c in made if c in signs), [], [], [])

        parts = (piece for part in sentences(text) for piece in front_end(sounds, part)[0])
        for n, piece in enumerate(parts):
            audio = one_part(piece, language, voice, speed, n == 0)
            yield (np.concatenate([np.zeros(3600, np.float32), audio]) if n else audio), 24000

elif engine == "moss":
    import sentencepiece

    def read(name):
        with open(f"{folder}/{name}", encoding="utf-8") as file:
            return json.load(file)

    manifest, shape, codec = read("browser_poc_manifest.json"), read("tts_browser_onnx_meta.json"), read("codec_browser_onnx_meta.json")
    config, prompts = manifest["tts_config"], manifest["prompt_templates"]
    letters = sentencepiece.SentencePieceProcessor(model_file=f"{folder}/tokenizer.model")
    first, following, frame_of, to_sound = (session(f"{folder}/{name}.onnx") for name in ("moss_tts_prefill", "moss_tts_decode_step", "moss_tts_local_fixed_sampled_frame", "moss_audio_tokenizer_decode_step"))
    ready_voices = {v["voice"]: v["prompt_audio_codes"] for v in manifest["builtin_voices"]}
    RATE, CHANNELS, LAYERS = codec["codec_config"]["sample_rate"], config["n_vq"], shape["model_config"]["audio_codebook_sizes"][0]
    # One frame is 80 ms.
    LONGEST = 375
    random = np.random.default_rng()

    def named(made, feeds):
        return dict(zip([o.name for o in made.get_outputs()], made.run(None, feeds)))

    def rows(tokens, slot=None):
        """A line for each token: the text, or the slot and the sounds of one frame."""
        made = np.full((len(tokens), CHANNELS + 1), config["audio_pad_token_id"], np.int32)
        for line, token in zip(made, tokens):
            if slot is None:
                line[0] = token
            else:
                line[0], line[1:] = slot, token[:CHANNELS]
        return made

    def frames(codes, text):
        tokens = [*prompts["user_prompt_prefix_token_ids"], config["audio_start_token_id"]]
        after = [config["audio_end_token_id"], *prompts["user_prompt_after_reference_token_ids"], *letters.encode(text, out_type=int),
                 *prompts["assistant_prompt_prefix_token_ids"], config["audio_start_token_id"]]
        asked = np.concatenate([rows(tokens), rows(codes, config["audio_user_slot_token_id"]), rows(after)])[None]
        state = named(first, {"input_ids": asked, "attention_mask": np.ones(asked.shape[:2], np.int32)})
        length, heard = asked.shape[1], np.zeros((1, CHANNELS, LAYERS), np.int32)
        for _ in range(LONGEST):
            chance = random.random((1, CHANNELS + 1), np.float32)
            hidden = state["global_hidden"]
            made = named(frame_of, {"global_hidden": hidden[:, -1] if hidden.ndim == 3 else hidden, "repetition_seen_mask": heard, "assistant_random_u": chance[0, :1], "audio_random_u": chance[:, 1:]})
            if not int(made["should_continue"].reshape(-1)[0]):
                return
            frame = made["frame_token_ids"].reshape(-1)
            heard[0, np.arange(CHANNELS), frame] = 1
            yield frame
            feeds = {name: state[name.replace("past_", "present_")] for name in shape["onnx"]["decode_input_names"][2:]}
            state = named(following, {"input_ids": rows([frame], config["audio_assistant_slot_token_id"])[None], "past_valid_lengths": np.array([length], np.int32), **feeds})
            length += 1

    def decoder():
        """Frames in, sound out; it remembers what came before."""
        memory, passed = {}, []
        for spec in codec["streaming_decode"]["transformer_offsets"]:
            memory[spec["input_name"]] = np.zeros(spec["shape"], np.int32)
            passed.append((spec["input_name"], spec["output_name"]))
        for spec in codec["streaming_decode"]["attention_caches"]:
            for part, empty in (("offset", np.zeros(spec["offset_shape"], np.int32)), ("cached_keys", np.zeros(spec["cache_shape"], np.float32)),
                                ("cached_values", np.zeros(spec["cache_shape"], np.float32)), ("cached_positions", np.full(spec["positions_shape"], -1, np.int32))):
                memory[spec[f"{part}_input_name"]] = empty
                passed.append((spec[f"{part}_input_name"], spec[f"{part}_output_name"]))

        def decode(part):
            made = named(to_sound, {"audio_codes": np.array([part], np.int32), "audio_code_lengths": np.array([len(part)], np.int32), **memory})
            memory.update((into, made[out]) for into, out in passed)
            return made["audio"][0, :, : int(made["audio_lengths"].reshape(-1)[0])].mean(axis=0)

        return decode

    def sentences(text):
        """Parts the model can hold in mind: whole sentences, up to 75 tokens together."""
        found = []
        for part in re.split(r"(?<=[.!?…])\s+|(?<=[。！？；])", " ".join(text.split())):
            words = [part]
            if len(letters.encode(part)) > 75:
                words = [w for w in re.split(r"(?<=[,;:])\s+|(?<=[，、：])", part) if w]
                words = [w[n : n + 200] for w in words for n in range(0, len(w), 200)]
            for part in words:
                if found and len(letters.encode(found[-1] + part)) <= 75:
                    found[-1] += ("" if re.search(r"[\u3040-\u30ff\u3400-\u9fff]", part[:1]) else " ") + part
                elif part.strip():
                    found.append(part)
        return found

    def spoken(text, codes):
        for n, part in enumerate(sentences(text)):
            if not any(c.isalnum() for c in part):
                continue
            if n:
                yield np.zeros(int(RATE * 0.24), np.float32), RATE
            if part[-1].isalnum():
                part += "."
            decode, waiting, size = decoder(), [], 4
            for frame in frames(codes, part):
                waiting.append(frame)
                if len(waiting) >= size:
                    yield decode(waiting), RATE
                    waiting, size = [], 12
            if waiting:
                yield decode(waiting), RATE

    def codes_of(audio):
        """What the model needs to know of a voice."""
        encode = session(f"{folder}/moss_audio_tokenizer_encode.onnx")
        two = np.repeat(audio[None, None], codec["codec_config"]["channels"], axis=1).astype(np.float32)
        made = named(encode, {"waveform": two, "input_lengths": np.array([len(audio)], np.int32)})
        return made["audio_codes"][0, : int(made["audio_code_lengths"].reshape(-1)[0]), :CHANNELS].tolist()

    def speak(text, voice, speed, _):
        if voice not in ready_voices:
            with open(f"{folder}/own/{voice}.json", encoding="utf-8") as file:
                ready_voices[voice] = json.load(file)["codes"]
        parts = spoken(text, ready_voices[voice])
        return parts if abs(speed - 1) < 0.02 else slower(parts, speed, RATE)

elif engine == "pocket":
    import http.client
    import secrets
    import socket
    import subprocess
    import time

    PROGRAM = next(p for p in glob.glob(f"{glob.escape(folder)}/pocket-tts-*/**/pocket-tts*", recursive=True) if os.path.isfile(p) and os.path.basename(p) in ("pocket-tts.exe", "pocket-tts"))
    server, port, at_hand = None, 0, None

    def started(language, voice):
        """Its own server, with the model of one language at a time."""
        global server, port, at_hand
        if at_hand == language and server.poll() is None:
            return
        if server:
            server.kill()
            server.wait()
        place = f"{folder}/{language}"
        with open(f"{place}/config.yaml", encoding="utf-8") as file:
            lines = file.read().splitlines()
        # It takes its files from here and asks nobody for them.
        paths = {"weights_path:": f"{place}/model.safetensors", "tokenizer_path:": f"{place}/tokenizer.json"}
        lines = [next((line[: line.index(k)] + k + " " + json.dumps(v) for k, v in paths.items() if line.strip().startswith(k)), line) for line in lines if not line.startswith("weights_path_without")]
        with open(f"{place}/here.yaml", "w", encoding="utf-8") as file:
            file.write("\n".join(lines))
        with socket.socket() as free:
            free.bind(("127.0.0.1", 0))
            port = free.getsockname()[1]
        how = [PROGRAM, "serve", "--host", "127.0.0.1", "--port", str(port), "--config", f"{place}/here.yaml", "--default-voice", voice]
        # Half the memory, and quicker too, but not on the processors without AVX2.
        if "-v2" not in PROGRAM:
            how.append("--quantize")
        # It ends with this program: the Hub keeps both in one job.
        server = subprocess.Popen(how, env={**os.environ, "RAYON_NUM_THREADS": str(THREADS), "HF_HUB_OFFLINE": "1"}, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL)
        at_hand = language

    def pocket(text, language, voice):
        path = f"{folder}/{language}/embeddings/{voice}.safetensors"
        started(language, path)
        with open(path, "rb") as file:
            speaker = file.read()
        edge = secrets.token_hex(16)
        body = f'--{edge}\r\nContent-Disposition: form-data; name="text"\r\n\r\n{text}\r\n--{edge}\r\nContent-Disposition: form-data; name="voice_wav"; filename="voice.safetensors"\r\nContent-Type: application/octet-stream\r\n\r\n'
        for _ in range(1200):
            if server.poll() is not None:
                raise RuntimeError("its program did not start here")
            link = http.client.HTTPConnection("127.0.0.1", port, timeout=110)
            try:
                link.connect()
                break
            except OSError:
                time.sleep(0.05)
        try:
            link.request("POST", "/tts", body.encode() + speaker + f"\r\n--{edge}--\r\n".encode(), {"Content-Type": f"multipart/form-data; boundary={edge}"})
            said = link.getresponse()
            if said.status != 200:
                raise RuntimeError(f"its program answered {said.status}")
            # The head of a wav file.
            said.read(44)
            left = b""
            while piece := said.read1(65536):
                piece = left + piece
                even = len(piece) // 2 * 2
                left = piece[even:]
                yield np.frombuffer(piece[:even], "<i2").astype(np.float32) / 32768, 24000
        finally:
            # Who stops listening stops it.
            link.close()

    def speak(text, voice, speed, _):
        language, voice = voice.split("/")
        # It loses sounds beside these.
        text = " ".join(text.translate(str.maketrans({"’": "'", "‘": "'", "“": '"', "”": '"', "„": '"', "–": ",", "—": ","})).split())
        parts = pocket(text, language, voice)
        return parts if abs(speed - 1) < 0.02 else slower(parts, speed, 24000)

else:
    RATE = 16000
    if CPP:
        import http.client
        import secrets
        import socket
        import subprocess
        import time

        with socket.socket() as free:
            free.bind(("127.0.0.1", 0))
            port = free.getsockname()[1]
        # Any program here could ask it; only who knows this path gets an answer.
        secret = "/" + secrets.token_hex(16)
        how = [CPP, "-m", f"{folder}/ggml-large-v3-turbo-q5_0.bin", "--host", "127.0.0.1", "--port", str(port), "--request-path", secret,
               "-t", str(THREADS if device == "cpu" else 2), "-l", "auto", "-nt", "-nc", "-sns", "-nlp"]
        # It ends with this program: the Hub keeps both in one job.
        server = subprocess.Popen(how, cwd=os.path.dirname(CPP), stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL)

        def whisper(audio, language):
            wav, edge = written(audio, RATE, "wav"), secrets.token_hex(16)
            fields = {"language": language.split("-")[0] or "auto", "temperature": "0", "response_format": "json"}
            body = "".join(f'--{edge}\r\nContent-Disposition: form-data; name="{k}"\r\n\r\n{v}\r\n' for k, v in fields.items())
            body += f'--{edge}\r\nContent-Disposition: form-data; name="file"; filename="a.wav"\r\nContent-Type: audio/wav\r\n\r\n'
            for _ in range(1200):
                if server.poll() is not None:
                    raise RuntimeError("whisper.cpp did not start here" + ("" if device == "cpu" else ". Choose the processor"))
                link = http.client.HTTPConnection("127.0.0.1", port, timeout=110)
                try:
                    link.connect()
                    break
                except OSError:
                    time.sleep(0.05)
            link.request("POST", f"{secret}/inference", body.encode() + wav + f"\r\n--{edge}--\r\n".encode(), {"Content-Type": f"multipart/form-data; boundary={edge}"})
            said = link.getresponse()
            text = said.read().decode(errors="replace")
            link.close()
            if said.status != 200:
                raise RuntimeError(f"whisper.cpp answered {said.status}")
            return " ".join(json.loads(text)["text"].split())
    elif engine == "cohere-nano":
        import transcribe_cpp

        KNOWN = "ar de el en es fr it ja ko nl pl pt vi zh".split()
        # A card of its own before the one inside the processor.
        found = {d.device_type: d for d in reversed(transcribe_cpp.backends())}
        place = found.get("cpu") if device == "cpu" else found.get("gpu") or found.get("igpu")
        if not place:
            raise RuntimeError("the graphics card could not be used. Choose the processor.")
        nano = transcribe_cpp.Model(f"{folder}/cohere-transcribe-2.0-nano-Q8_0.gguf", device=place)
        talk = nano.session(n_threads=THREADS if device == "cpu" else 2)
    else:
        import onnx_asr

        size = "int8" if device == "cpu" else "fp16"
        name = {"parakeet": "nemo-parakeet-tdt-0.6b-v3", "whisper": "onnx-community/whisper-large-v3-turbo"}[engine]
        model = onnx_asr.load_model(name, folder, quantization=size, providers=PROVIDERS, sess_options=options)
        for part in ("_encoder", "_decoder", "_decoder_joint"):
            if made := getattr(model.asr, part, None):
                if made.get_providers()[0] != WANTED:
                    raise RuntimeError("the graphics card could not be used. Choose another way to run it.")
                # The small one runs for every word, and giving back each time would cost more than it holds.
                if part == "_encoder":
                    lean(made)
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

    def understood(audio, language):
        if CPP:
            return whisper(audio, language)
        if engine == "cohere-nano":
            code = language.split("-")[0]
            if code and code not in KNOWN:
                raise ValueError(f"it does not understand this language ({code}). Whisper does")
            return talk.run(np.ascontiguousarray(audio, np.float32), language=code or None, timestamps="none").text.strip()
        how = {"language": language.split("-")[0]} if language and engine == "whisper" else {}
        return model.recognize(audio, sample_rate=RATE, **how).strip()

    def hear(audio, language=""):
        parts = (np.concatenate([SILENCE, p, SILENCE]) for p in pieces(audio))
        text = " ".join(filter(None, (understood(p, language) for p in parts)))
        # Quiet noise is heard as ".".
        return text if any(c.isalnum() for c in text) else ""


def say(what):
    print(json.dumps(what), file=out, flush=True)


def answer(ask):
    if ask.get("check"):
        if engine in ("parakeet", "whisper", "cohere-nano"):
            hear(np.zeros(16000, np.float32))
        return {"ok": True}
    if "learn" in ask:
        try:
            recording = sound(base64.b64decode(ask["learn"]), RATE)
        except (av.FFmpegError, IndexError):
            raise ValueError("this recording could not be read") from None
        loud = np.flatnonzero(np.abs(recording) > 0.01)
        recording = recording[loud[0] : loud[-1] + 1][: RATE * 20] if len(loud) else recording[:0]
        if len(recording) < RATE * 3:
            raise ValueError("this recording is too short or too quiet. Say something for 5 to 20 seconds.")
        return {"codes": codes_of(recording)}
    if "recording" in ask:
        try:
            recording = sound(base64.b64decode(ask["recording"]), RATE)
        except (av.FFmpegError, IndexError):
            raise ValueError("this recording could not be read") from None
        return {"text": hear(recording, ask["language"])}
    made = False
    for part in files(speak(ask["text"], ask["file"] if engine == "pocket" else ask["voice"], ask["speed"], ask.get("language", "")), ask["format"]):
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
