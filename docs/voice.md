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
