import { useState, type CSSProperties } from 'react';

export interface Cover {
  title: string;
  cover: { bg: string; fg: string; deco: string };
  /** Cover picture; the typographic cover shows while it loads or when it fails. */
  image?: string | null;
}

/** The book's cover picture over a typographic placeholder cover. */
// ratio (width / height) sizes a cover whose height is "auto" from its width.
export function NovelCover({ novel, w, h, fs, ratio, style }: { novel: Cover; w: number | string; h: number | string; fs: number; ratio?: number; style?: CSSProperties }) {
  const { bg, fg, deco } = novel.cover;
  const [failed, setFailed] = useState<string | null>(null);
  const image = novel.image || null;
  // A failed picture is hidden, not unmounted: Safari 12 can report the error before React
  // has inserted the <img>, and removing it then throws NotFoundError.
  return (
    <div className={ratio ? 'cover cover--ratio' : 'cover'}
      style={{ width: w, height: h, background: bg, color: fg, aspectRatio: ratio, ['--cover-ratio' as string]: ratio && `${100 / ratio}%`, ...style }}>
      <div className="cover__deco" style={{ background: deco }} />
      <div className="cover__title" style={{ fontSize: fs }}>{novel.title}</div>
      {image && <img className="cover__img" src={image} alt="" loading="lazy" hidden={failed === image} onError={() => setFailed(image)} />}
    </div>
  );
}
