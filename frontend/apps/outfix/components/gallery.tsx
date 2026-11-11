'use client';
import { useState } from 'react';
import Image from 'next/image';
import { imgUrl } from '../lib/api';

export default function Gallery({ images, name }: { images: string[]; name: string }) {
  const [active, setActive] = useState(0);
  const list = images.length ? images : [''];
  return (
    <div>
      <div className="gallery-main">
        <Image src={imgUrl(list[active])} alt={`${name} ${active + 1}`} width={720} height={960} unoptimized priority />
      </div>
      {list.length > 1 && (
        <div className="gallery-thumbs">
          {list.map((u, i) => (
            <button key={i} onClick={() => setActive(i)} className={i === active ? 'on' : ''} aria-label={`Image ${i + 1}`}>
              <Image src={imgUrl(u)} alt="" width={72} height={96} unoptimized />
            </button>
          ))}
        </div>
      )}
    </div>
  );
}
