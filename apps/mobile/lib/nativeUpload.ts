// CR-2-07: native media upload adapter for React Native.
// expo-file-system SDK 54: createUploadTask lives on /legacy; the signed
// PUT URL needs raw binary content (never multipart).
import {
  cacheDirectory,
  copyAsync,
  createUploadTask,
  getInfoAsync,
  FileSystemUploadType,
  type UploadTask,
} from 'expo-file-system/legacy';
import * as ImagePicker from 'expo-image-picker';
import { createUploadIntent, finalizeMedia } from '@dressrent/api-client';
import { getSessionGeneration } from './session';

export const ALLOWED_MIME: Record<string, string> = {
  jpg: 'image/jpeg', jpeg: 'image/jpeg', png: 'image/png', webp: 'image/webp',
};
export const MAX_BYTES = 10 * 1024 * 1024;

export interface Picked { uri: string; fileName: string; size: number; mime: string }

function ext(name: string): string {
  const m = /\.([a-zA-Z0-9]+)$/.exec(name);
  return m ? m[1].toLowerCase() : '';
}

/// Pick one image; returns null on cancel.
export async function pickImage(): Promise<Picked | null> {
  const r = await ImagePicker.launchImageLibraryAsync({
    mediaTypes: ['images'],
    allowsEditing: false,
    quality: 0.85,
  });
  if (r.canceled || r.assets.length === 0) return null;
  const a = r.assets[0];
  const mime = a.mimeType ?? ALLOWED_MIME[ext(a.fileName ?? a.uri)] ?? '';
  if (!Object.values(ALLOWED_MIME).includes(mime)) {
    throw new Error('MIME_REJECTED: only JPEG, PNG and WebP are accepted');
  }
  if (a.fileSize != null && a.fileSize > MAX_BYTES) {
    throw new Error('FILE_TOO_LARGE: maximum 10 MB');
  }
  return { uri: a.uri, fileName: a.fileName ?? 'upload.jpg', size: a.fileSize ?? 0, mime };
}

/// Android content:// URIs may not be uploadable in place — copy to cache.
async function uploadableUri(picked: Picked): Promise<string> {
  if (!picked.uri.startsWith('content://')) return picked.uri;
  const dest = `${cacheDirectory ?? ''}up-${Date.now()}-${picked.fileName}`;
  await copyAsync({ from: picked.uri, to: dest });
  return dest;
}

export interface UploadHandle {
  promise: Promise<string>; // finalized media_id
  cancel: () => Promise<void>;
}

/// intent -> signed PUT (binary) -> finalize. Session generation is captured
/// before each phase and re-checked so a logout/account switch abandons the
/// work rather than attaching it to the new session.
export function startUpload(
  apiBase: string,
  token: string,
  purpose: string,
  picked: Picked,
  onProgress?: (sent: number, total: number) => void,
): UploadHandle {
  let task: UploadTask | null = null;
  const gen = getSessionGeneration();
  const live = () => {
    if (getSessionGeneration() !== gen) throw new Error('SESSION_SUPERSEDED');
  };

  const run = async (): Promise<string> => {
    live();
    const uri = await uploadableUri(picked);
    // Real size from the filesystem — never trust the picker's report alone.
    const info = await getInfoAsync(uri);
    const realSize = info.exists ? info.size : picked.size;
    if (realSize > MAX_BYTES) throw new Error('FILE_TOO_LARGE: maximum 10 MB');

    live();
    const intent = await createUploadIntent(apiBase, token, purpose, picked.mime, realSize);

    live();
    // Signed URL used verbatim — exp + sig query params are required.
    const result = await new Promise<{ status: number }>((resolve, reject) => {
      task = createUploadTask(
        `${apiBase.replace(/\/$/, '')}${intent.url}`,
        uri,
        {
          httpMethod: 'PUT',
          uploadType: FileSystemUploadType.BINARY_CONTENT,
          headers: { 'content-type': picked.mime },
        },
        onProgress
          ? (p) => onProgress(p.totalBytesSent, p.totalBytesExpectedToSend)
          : undefined,
      );
      task
        .uploadAsync()
        .then((r) => resolve({ status: r?.status ?? 0 }))
        .catch(reject);
    });
    if (result.status < 200 || result.status >= 300) {
      throw new Error(`UPLOAD_FAILED: status ${result.status}`);
    }

    live();
    // Uploaded but not finalized is recoverable: finalizeMedia is idempotent
    // on the server (state transition), so a retry is safe.
    await finalizeMedia(apiBase, token, intent.media_id);
    return intent.media_id;
  };

  return {
    promise: run(),
    cancel: async () => {
      await task?.cancelAsync();
    },
  };
}
