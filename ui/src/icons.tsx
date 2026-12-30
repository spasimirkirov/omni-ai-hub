// One icon for each thing a model can do, the same everywhere.
import { ArrowDownWideNarrow, AudioLines, Eye, GitFork, Image, MessageSquare, Mic, Shapes, Sparkles, Video } from 'lucide-react';
import type { LucideIcon } from 'lucide-react';
import type { Service } from './types.ts';

export const ABILITY_ICONS: Record<Service, LucideIcon> = {
  chat: MessageSquare, vision: Eye, reasoning: Sparkles, images: Image, tts: AudioLines, stt: Mic, decision: GitFork, embeddings: Shapes, rerank: ArrowDownWideNarrow, video: Video,
};
