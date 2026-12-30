# Started by Omni AI Hub (edge.rs) as a program of its own. One JSON object a line, in and out:
# {"voices": true} or {"text", "voice", "rate"}; the answer has "voices", "audio" (base64 mp3) or "error".
import asyncio
import base64
import json
import sys

import edge_tts


async def answer(ask):
    if ask.get("voices"):
        return {"voices": await edge_tts.list_voices()}
    audio = bytearray()
    async for part in edge_tts.Communicate(ask["text"], ask["voice"], rate=ask["rate"]).stream():
        if part["type"] == "audio":
            audio.extend(part["data"])
    return {"audio": base64.b64encode(audio).decode()}


async def main():
    while line := await asyncio.to_thread(sys.stdin.buffer.readline):
        try:
            said = await answer(json.loads(line))
        except Exception as error:
            said = {"error": f"{type(error).__name__}: {error}"}
        print(json.dumps(said), flush=True)


asyncio.run(main())
