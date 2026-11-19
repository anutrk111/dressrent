'use client';
import { downloadIntent, getMe, listLanding, saveLanding, setLandingStatus, uploadMedia } from '@dressrent/api-client';
import { Button } from '@dressrent/ui';
import { useCallback, useEffect, useState } from 'react';
import { BFF } from '../../../lib/session';

type Audience = 'women' | 'men';
type Dress = {
  id: string;
  name: string;
  category: string;
  group: string;
  colour: string;
  fabric: string;
  description: string;
  rentRupees: string;
  depositRupees: string;
  imageId: string;
  preview: string;
  audience: Audience;
  occasions: string;
  fresh: boolean;
};

const fieldClass = 'flex h-9 w-full rounded-md border border-input bg-transparent px-3 text-sm text-foreground placeholder:text-muted-foreground focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-ring';

const blank = (id: string): Dress => ({
  id,
  name: '',
  category: '',
  group: '',
  colour: '',
  fabric: '',
  description: '',
  rentRupees: '',
  depositRupees: '',
  imageId: '',
  preview: '',
  audience: 'women',
  occasions: '',
  fresh: false,
});

function text(value: unknown) {
  return typeof value === 'string' ? value : '';
}

function dressId(name: string, taken: string[]) {
  const base = name.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-+|-+$/g, '').slice(0, 32) || 'dress';
  let id = base;
  let n = 2;
  while (taken.includes(id)) {
    id = `${base.slice(0, 28)}-${n}`;
    n += 1;
  }
  return id;
}

function rupeesToPaise(value: string) {
  const rupees = Number(value);
  if (!Number.isFinite(rupees) || rupees <= 0 || rupees > 10_000_000) return null;
  const paise = Math.round(rupees * 100);
  return Number.isInteger(paise) && paise > 0 && paise <= 1_000_000_000 ? paise : null;
}

function occasionsOf(value: string) {
  return value.split(',').map((item) => item.trim()).filter(Boolean);
}

async function livePreview(imageId: string) {
  if (!imageId) return '';
  try {
    const intent = await downloadIntent(BFF, '', imageId);
    return `${BFF}${intent.url}`;
  } catch {
    return '';
  }
}

export function DressesTab() {
  const [dresses, setDresses] = useState<Dress[]>([]);
  const [version, setVersion] = useState(0);
  const [live, setLive] = useState(false);
  const [allowed, setAllowed] = useState(true);
  const [ready, setReady] = useState(false);
  const [busy, setBusy] = useState('');
  const [notice, setNotice] = useState('');
  const [error, setError] = useState('');

  const load = useCallback(async () => {
    setError('');
    const [me, landing] = await Promise.all([getMe(BFF, ''), listLanding(BFF, '')]);
    setAllowed(me.is_admin || me.permissions.includes('content.manage'));
    const section = landing.sections.find((item) => item.key === 'dresses');
    const payload = section?.payload ?? {};
    const items = Array.isArray(payload.items) ? payload.items : [];
    const next = (await Promise.all(items.map(async (item) => {
      if (!item || typeof item !== 'object') return null;
      const row = item as Record<string, unknown>;
      const imageId = text(row.image_id);
      const rent = typeof row.rent_paise === 'number' ? row.rent_paise : 0;
      const deposit = typeof row.deposit_paise === 'number' ? row.deposit_paise : 0;
      const dress: Dress = {
        id: text(row.id) || 'dress',
        name: text(row.name),
        category: text(row.category),
        group: text(row.group),
        colour: text(row.colour),
        fabric: text(row.fabric),
        description: text(row.description),
        rentRupees: rent > 0 ? String(rent / 100) : '',
        depositRupees: deposit > 0 ? String(deposit / 100) : '',
        imageId,
        preview: await livePreview(imageId),
        audience: row.audience === 'men' ? 'men' : 'women',
        occasions: Array.isArray(row.occasions) ? row.occasions.filter((value): value is string => typeof value === 'string').join(', ') : '',
        fresh: row.fresh === true,
      };
      return dress;
    }))).filter((item): item is Dress => item !== null);
    setDresses(next);
    setVersion(section?.version ?? 0);
    setLive(section?.status === 'published');
    setReady(true);
  }, []);

  useEffect(() => {
    void load().catch((reason: unknown) => {
      setError(reason instanceof Error ? reason.message : 'The dress editor could not be opened.');
      setReady(true);
    });
  }, [load]);

  const patch = (index: number, change: Partial<Dress>) => {
    setDresses((current) => current.map((item, itemIndex) => (itemIndex === index ? { ...item, ...change } : item)));
  };

  const upload = async (index: number, file: File | undefined) => {
    if (!file) return;
    if (!['image/jpeg', 'image/png', 'image/webp'].includes(file.type) || file.size > 10 * 1024 * 1024) {
      setError('Choose a JPEG, PNG, or WebP up to 10 MB.');
      return;
    }
    setBusy('upload');
    setError('');
    setNotice('');
    try {
      const bytes = new Uint8Array(await file.arrayBuffer());
      const imageId = await uploadMedia(BFF, '', 'CATALOG_PUBLIC', bytes, file.type);
      patch(index, { imageId, preview: URL.createObjectURL(file) });
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : 'The photo could not be uploaded.');
    } finally {
      setBusy('');
    }
  };

  const publish = async () => {
    if (dresses.length === 0) {
      setError('Add at least one dress before showing it on the site.');
      return;
    }
    const payloadItems = [];
    for (const dress of dresses) {
      const rent = rupeesToPaise(dress.rentRupees);
      const deposit = rupeesToPaise(dress.depositRupees);
      const occasions = occasionsOf(dress.occasions);
      const fields = [dress.name, dress.category, dress.group, dress.colour, dress.fabric, dress.description];
      if (!dress.imageId || fields.some((value) => value.trim().length === 0) || rent === null || deposit === null) {
        setError(`${dress.name.trim() || 'Each dress'} needs a photo, name, category, style, colour, fabric, description, daily rent, and refundable deposit.`);
        return;
      }
      if (occasions.length > 8 || occasions.some((item) => item.length > 32)) {
        setError('Use at most eight occasions, each 32 characters or fewer.');
        return;
      }
      payloadItems.push({
        id: dress.id,
        name: dress.name.trim(),
        category: dress.category.trim(),
        group: dress.group.trim(),
        colour: dress.colour.trim(),
        fabric: dress.fabric.trim(),
        description: dress.description.trim(),
        rent_paise: rent,
        deposit_paise: deposit,
        image_id: dress.imageId,
        audience: dress.audience,
        occasions,
        fresh: dress.fresh,
      });
    }
    setBusy('save');
    setError('');
    setNotice('');
    const site = window.location.hostname === 'localhost' || window.location.hostname === '127.0.0.1'
      ? 'http://127.0.0.1:3100'
      : 'https://outfixx.com';
    const page = window.open(site, '_blank');
    try {
      await saveLanding(BFF, '', 'dresses', { items: payloadItems }, version);
      await setLandingStatus(BFF, '', 'dresses', 'published');
      await load();
      try { page?.location.replace(`${site}/collections/couture?shown=${Date.now()}`); } catch { /* the site is already open */ }
      setNotice('These dresses are showing on the customer site.');
    } catch (reason) {
      const code = reason instanceof Error ? reason.message : 'FAILED';
      setError(code === 'FORBIDDEN' ? 'You need permission to change the website dresses.' : code === 'VERSION_CONFLICT_OR_INVALID' ? 'Those details could not be published. Check each dress, then try again.' : 'The dresses could not be published.');
    } finally {
      setBusy('');
    }
  };

  const hide = async () => {
    setBusy('hide');
    setError('');
    setNotice('');
    try {
      await setLandingStatus(BFF, '', 'dresses', 'draft');
      await load();
      setNotice('The site is using its original dresses again.');
    } catch (reason) {
      const code = reason instanceof Error ? reason.message : 'FAILED';
      setError(code === 'FORBIDDEN' ? 'You need permission to change the website dresses.' : 'The dresses could not be hidden.');
    } finally {
      setBusy('');
    }
  };

  return (
    <div className="grid max-w-5xl gap-6">
      <div className="flex flex-wrap items-end justify-between gap-4">
        <p className="max-w-xl text-sm text-muted-foreground">
          Photos, names, and prices here are what the customer site shows. Listings and units stay the supplier catalog. Until you show a dress, the site keeps its original list.
        </p>
        <div className="flex gap-2">
          {live ? <Button variant="outline" disabled={!ready || !allowed || busy !== ''} onClick={() => void hide()}>{busy === 'hide' ? 'Hiding…' : 'Use the original list'}</Button> : null}
          <Button disabled={!ready || !allowed || busy !== ''} onClick={() => void publish()}>{busy === 'save' ? 'Opening…' : 'Show on the site'}</Button>
        </div>
      </div>
      {error ? <p role="alert" className="text-sm text-destructive">{error}</p> : null}
      {notice ? <p role="status" className="text-sm">{notice}</p> : null}
      {!allowed ? <p className="text-sm text-destructive">You need permission to change the website dresses.</p> : null}
      <p className="text-sm text-muted-foreground">{ready ? (live ? 'These dresses are live on the customer site.' : 'Nothing from this editor is live. The site is still using its original dresses.') : 'Opening the dresses…'}</p>
      <div>
        <Button
          variant="outline"
          size="sm"
          disabled={!allowed || busy !== '' || dresses.length >= 40}
          onClick={() => setDresses((current) => current.length >= 40 ? current : [...current, blank(dressId('dress', current.map((item) => item.id)))])}
        >
          Add dress
        </Button>
      </div>
      <div className="grid gap-4">
        {dresses.map((dress, index) => (
          <article key={dress.id} className="grid gap-3 rounded-md border border-border bg-card p-4 lg:grid-cols-[180px_1fr]">
            <div className="grid gap-2">
              {dress.preview ? <img src={dress.preview} alt="" className="aspect-[3/4] w-full rounded-md object-cover" /> : <div className="grid aspect-[3/4] w-full place-items-center rounded-md bg-muted text-xs text-muted-foreground">No photo</div>}
              <label className="text-sm">
                <span className="sr-only">Photo for {dress.name || `dress ${index + 1}`}</span>
                <input
                  className="block w-full"
                  type="file"
                  accept="image/jpeg,image/png,image/webp"
                  disabled={!allowed || busy !== ''}
                  onChange={(event) => {
                    const file = event.target.files?.[0];
                    event.target.value = '';
                    void upload(index, file);
                  }}
                />
              </label>
            </div>
            <div className="grid gap-3 sm:grid-cols-2">
              <label className="grid gap-1 text-xs text-muted-foreground">Name<input className={fieldClass} maxLength={80} value={dress.name} onChange={(event) => patch(index, { name: event.target.value })} /></label>
              <label className="grid gap-1 text-xs text-muted-foreground">Category<input className={fieldClass} maxLength={40} value={dress.category} onChange={(event) => patch(index, { category: event.target.value })} /></label>
              <label className="grid gap-1 text-xs text-muted-foreground">Style<input className={fieldClass} maxLength={40} placeholder="Lehenga, Saree, Sherwani" value={dress.group} onChange={(event) => patch(index, { group: event.target.value })} /></label>
              <label className="grid gap-1 text-xs text-muted-foreground">Women or men
                <select className="h-9 rounded-md border border-input bg-background px-3 text-sm text-foreground" value={dress.audience} onChange={(event) => patch(index, { audience: event.target.value === 'men' ? 'men' : 'women' })}>
                  <option value="women">Women</option>
                  <option value="men">Men</option>
                </select>
              </label>
              <label className="grid gap-1 text-xs text-muted-foreground">Colour<input className={fieldClass} maxLength={40} value={dress.colour} onChange={(event) => patch(index, { colour: event.target.value })} /></label>
              <label className="grid gap-1 text-xs text-muted-foreground">Fabric<input className={fieldClass} maxLength={80} value={dress.fabric} onChange={(event) => patch(index, { fabric: event.target.value })} /></label>
              <label className="grid gap-1 text-xs text-muted-foreground sm:col-span-2">Short description<input className={fieldClass} maxLength={400} value={dress.description} onChange={(event) => patch(index, { description: event.target.value })} /></label>
              <label className="grid gap-1 text-xs text-muted-foreground">Daily rent (₹)<input className={fieldClass} inputMode="decimal" value={dress.rentRupees} onChange={(event) => patch(index, { rentRupees: event.target.value })} /></label>
              <label className="grid gap-1 text-xs text-muted-foreground">Refundable deposit (₹)<input className={fieldClass} inputMode="decimal" value={dress.depositRupees} onChange={(event) => patch(index, { depositRupees: event.target.value })} /></label>
              <label className="grid gap-1 text-xs text-muted-foreground sm:col-span-2">Occasions, separated by commas<input className={fieldClass} maxLength={280} placeholder="Bridal, Reception" value={dress.occasions} onChange={(event) => patch(index, { occasions: event.target.value })} /></label>
              <label className="flex items-center gap-2 text-sm text-foreground"><input type="checkbox" checked={dress.fresh} onChange={(event) => patch(index, { fresh: event.target.checked })} />New arrival</label>
              <button type="button" className="justify-self-start text-xs underline" onClick={() => setDresses((current) => current.filter((_, itemIndex) => itemIndex !== index))}>Remove</button>
            </div>
          </article>
        ))}
      </div>
    </div>
  );
}
