# Shared tools

With tools a model can do more than talk: search the web, open files, use a web page. They speak
[MCP](https://modelcontextprotocol.io), as in Claude Desktop, Cursor and LM Studio. None is built in.

1. **Tools › Install.** You see what will run on your computer, or which address will be asked, before you agree. What it needs, such as a key or folders, is in its **Settings** afterwards.
2. In a chat of the Playground there is nothing to turn on: the model takes the tool it needs. When one is missing, it asks you, and you see what will be installed before you say yes. Mail and Blender come only in this way.
   - **Mail** reads, searches and writes drafts in Gmail, Yahoo, iCloud and others, with an app password. It cannot send or delete.
   - **Blender** is the official one of Blender Lab. You download it from their page yourself, and add the file under **Add your own**.

   One you do not want is turned off on the **Tools** page.
   Under an answer from the news or a web search stand its **Sources**: the links come from the tool itself, not from the model.
3. When the model wants to use one, you see which and with what: **Allow once**, **Always allow this one** or **No**. If the tool
   changes after you allowed it, you are asked again.

Python and Node are not needed: the Hub downloads its own copies the first time (16 and 41 MB on Windows), into its own folder.

Your tools, their settings and what you allowed stay after a restart. A tool starts when it is first used; with **Auto start** on its
line it starts together with the Hub, so nobody waits for it.

## For your other programs

These are the tools every program can share: installed once, here. What belongs to one program, such as its own memory, stays
in that program.

- **Connections**, the program, **Shared tools**: turn on what it may use. At first it may use none.
- You are asked before a program uses one: **Allow once**, **Always allow this one** or **No**. What you allowed in the
  Playground does not count for programs.
- A program can ask for a tool or a provider that is missing. Nothing is installed before you say yes in the window.

For developers: [Connecting a program](connect.md), parts 5 to 7.

## Ready to install

| | What to know |
|---|---|
| Web search | Exa, free, no account. What is searched for is sent to them. |
| ComfyUI | By Comfy Org. The chat can make pictures with ComfyUI without it: see [Pictures with ComfyUI](comfyui.md). |
| Calendar | Only reads: what is on a day, what comes next, when you are free. Under **Settings** paste the secret address in iCal format of your Google Calendar, or any https address that ends in `.ics`; several with a space between them. Who has that address can read your calendar, so it is kept in the key store and no model sees it. The events a question needs go to the model you use. |
| News | Headlines with source, time and link from the public feeds of the BBC and The Guardian, and what is searched for on Google Trends. Under **Settings** your own RSS feeds and your country. The Guardian allows its feeds for personal use only: a commercial program should use other feeds. |
| Files | Begins with one empty folder of its own. Under **Settings** give it the folders it may use, or full access to the computer. |
| Browser | A window of Chrome or Edge without your sign-ins. |

## Your own

Paste an address, a command such as `npx -y a-server`, or the `mcpServers` settings of another program; or add a `.mcpb` file.
**Search the official list** looks in the registry of the MCP project. Nobody checks what is published there.

## Safety

- Only you can add a tool, in the window. A model or a program cannot.
- Keys and sign-ins are kept in the key store of your system. A tool does not get the other settings of your environment.
- A tool that runs on your computer can do what you can do: add only those you trust.
- What a web page, a mail, a calendar or the news says can try to mislead a model. That is why you are asked; think before you allow for always.
- With more than 12 tools the model looks for the right one first, so that small models do not get lost.
