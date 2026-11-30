import { invoke } from '@tauri-apps/api/core';
import { WIKI_KINDS, type WikiKind } from './wiki';

/*
 * The user's own wiki for every book (src-tauri/src/library/global_wiki.rs): a source
 * in one language written one way (dest) in another, with its type and a note. The
 * AI translation finds these in a chapter (exactly, or another spelling through the
 * vector search) and they win over the app's shared terms.
 */

export const GLOBAL_TYPES = WIKI_KINDS;
/** Languages a source can be written in, and a translation into. */
export const GLOBAL_SOURCE_LANGS = ['zh', 'ko', 'ja', 'en', 'vi'] as const;
export const GLOBAL_DEST_LANGS = ['vi', 'en'] as const;

export interface GlobalEntry {
  uid: string;
  source: string;
  dest: string;
  langSource: string;
  langDest: string;
  type: WikiKind;
  extraInfo: string;
  updatedAt: number;
}

export interface GlobalInput {
  uid?: string;
  source: string;
  dest: string;
  langSource: string;
  langDest: string;
  type: WikiKind;
  extraInfo: string;
}

export const listGlobalWiki = (user: string) => invoke<GlobalEntry[]>('global_wiki_list', { user });
export const saveGlobalWiki = (user: string, entry: GlobalInput) => invoke<GlobalEntry>('global_wiki_save', { user, entry });
export const removeGlobalWiki = (user: string, uid: string) => invoke<void>('global_wiki_remove', { user, uid });
