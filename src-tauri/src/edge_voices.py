# Started by Omni AI Hub (edge.rs) as a program of its own. One JSON object a line, in and out:
# {"voices": true}, answered with "voices", or {"text", "voice", "rate"}, answered with {"part": base64 mp3} after
# {"part"}, each followed by {"go": bool} from the Hub, and {"done": true} at the end. Or "error".
import asyncio
import base64
import contextlib
import json
import sys

import edge_tts


def say(what):
    print(json.dumps(what), flush=True)


async def hear():
    return await asyncio.to_thread(sys.stdin.buffer.readline)


async def goes_on(part):
    say({"part": base64.b64encode(part).decode()})
    return json.loads(await hear() or "{}").get("go")


async def answer(ask):
    if ask.get("voices"):
        return {"voices": await edge_tts.list_voices()}
    audio = bytearray()
    # Microsoft now and then closes the connection before any sound. The next try mostly works.
    speech = edge_tts.Communicate(ask["text"], ask["voice"], rate=ask["rate"], max_retries=4, retry_delay=0.5)
    async with contextlib.aclosing(speech.stream()) as parts:
        async for part in parts:
            if part["type"] == "audio":
                audio.extend(part["data"])
            if len(audio) > 2000:
                if not await goes_on(audio):
                    return {"done": True}
                audio.clear()
    if audio:
        await goes_on(audio)
    return {"done": True}


async def main():
    while line := await hear():
        try:
            said = await answer(json.loads(line))
        except edge_tts.exceptions.ConnectionClosedBeforeAudio:
            said = {"error": "Microsoft closed the connection 5 times before any sound came. Try again in a minute, or choose another voice."}
        except Exception as error:
            said = {"error": f"{type(error).__name__}: {error}"}
        say(said)


asyncio.run(main())
