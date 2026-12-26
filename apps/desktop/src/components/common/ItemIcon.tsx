/**
 * Ícone de um item do pack ou de um projeto das lojas (telas de Adicionar): a imagem do projeto
 * na fonte, com o desenho gerado do nome como reserva. O desenho fica à vista até a imagem
 * terminar de carregar, e volta se ela falhar (sem internet, imagem quebrada): uma imagem que só
 * demora não dispara erro nenhum, e sem isso o quadrado ficaria vazio. A caixa é a mesma nos dois
 * casos, para nada em volta mudar de lugar.
 */
import { useCallback, useState } from 'react';

import { cn } from '../../lib/cn';
import { imageSrc } from '../../lib/ipc/image-src';
import { NameTile, TileDrawing, type TileSize } from './PixelArt';

export interface ItemIconProps {
  /** O endereço que a fonte deu; `null` quando não há imagem. */
  url: string | null;
  /** O nome do item: a semente do desenho gerado. */
  name: string;
  size?: TileSize;
}

export function ItemIcon({ url, name, size = 'md' }: ItemIconProps) {
  const src = iconSrc(url);
  if (src === null) return <NameTile seed={name} size={size} />;
  // Endereço novo, imagem nova: o resultado da anterior não vale para ela.
  return <RemoteIcon key={src} src={src} name={name} size={size} />;
}

function RemoteIcon({ src, name, size }: { src: string; name: string; size: TileSize }) {
  const [state, setState] = useState<'loading' | 'loaded' | 'failed'>('loading');
  // A lista virtualizada monta a linha de novo ao rolar: a imagem que já está na memória do
  // navegador aparece direto, sem piscar o desenho.
  const showIfReady = useCallback((image: HTMLImageElement | null) => {
    if (image?.complete && image.naturalWidth > 0) setState('loaded');
  }, []);
  if (state === 'failed') return <NameTile seed={name} size={size} />;
  const loaded = state === 'loaded';
  return (
    <span className={cn('tile tile--image', size !== 'md' && `tile--${size}`)} aria-hidden="true">
      {loaded ? null : <TileDrawing seed={name} />}
      {/* `loading` antes de `src`: na ordem inversa o navegador pode começar a baixar na hora. */}
      <img
        ref={showIfReady}
        className={cn('tile__image', loaded && 'is-loaded')}
        loading="lazy"
        decoding="async"
        src={src}
        alt=""
        draggable={false}
        onLoad={() => {
          setState('loaded');
        }}
        onError={() => {
          setState('failed');
        }}
      />
    </span>
  );
}

/** O endereço para o WebView; `null` se não for `https:` nem `warden-img:`. */
function iconSrc(url: string | null): string | null {
  if (url === null) return null;
  let protocol: string;
  try {
    ({ protocol } = new URL(url));
  } catch {
    return null;
  }
  return protocol === 'https:' || protocol === 'warden-img:' ? imageSrc(url) : null;
}
