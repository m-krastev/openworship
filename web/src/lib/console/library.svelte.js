

// Inside the Media tab: videos and audio, music playlists, pictures or presentations (remembered on this computer).
export const MEDIA_KINDS = [
  { id: 'video', label: 'media_kind_video' },
  { id: 'music', label: 'media_kind_music' },
  { id: 'images', label: 'remote_kind_images' },
  { id: 'presentations', label: 'presentations' }
];

/** Which library tab is open. What each tab holds is in its own store (songs, bibles, custom, media). */
export class Library {
  tab = $state('songs'); // songs | bibles | custom | media | pco
  mediaKind = $state(
    (() => {
      try {
        const v = localStorage.getItem('ow_media_kind');
        return MEDIA_KINDS.some((k) => k.id === v) ? v : 'video';
      } catch {
        return 'video';
      }
    })()
  );

  setMediaKind = (k) => {
    if (k !== this.mediaKind) this.app.media.changes += 1;
    this.mediaKind = k;
    try {
      localStorage.setItem('ow_media_kind', k);
    } catch {}
  };

  pcoMounted = $state(false);

  constructor(app) {
    this.app = app;
    $effect(() => {
      if (this.tab === 'pco') this.pcoMounted = true;
    });
  }
}
