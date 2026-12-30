// What a model wrote, as it meant it: headings, lists, tables and code.
import Markdown from 'react-markdown';
import remarkGfm from 'remark-gfm';
import * as api from './api.ts';
import { Copy } from './ui.tsx';

function textOf(node: unknown): string {
  if (typeof node === 'string') return node;
  const n = node as { value?: string; children?: unknown[] } | undefined;
  return n?.value ?? n?.children?.map(textOf).join('') ?? '';
}

export function Words({ text }: { text: string }) {
  return (
    <div className="words break-words select-text">
      <Markdown remarkPlugins={[remarkGfm]} components={{
        // Opened in the browser of the user, and only by a click.
        a: ({ href, children }) => <button type="button" className="text-accent underline underline-offset-2" title={href} onClick={() => href && void api.openLink(href)}>{children}</button>,
        // A picture from the internet is not fetched: its address could carry away what was said.
        img: ({ alt, src }) => <span className="text-muted">[{alt || 'picture'}{typeof src === 'string' && `: ${src}`}]</span>,
        pre: ({ children, node }) => <div className="relative"><pre>{children}</pre><span className="absolute top-1.5 right-1.5"><Copy look="quiet" text={textOf(node)} /></span></div>,
      }}>{text}</Markdown>
    </div>
  );
}
