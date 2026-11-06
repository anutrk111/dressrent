import { getHealth } from '@dressrent/api-client';
export const dynamic = 'force-dynamic';
export default async function Page() {
  let status = 'temporarily unavailable';
  try { status = (await getHealth(process.env.API_URL ?? 'http://127.0.0.1:8787')).status; } catch { /* Display a safe dependency status. */ }
  return <main><p>Helios Micro Systems</p><h1>Operations workspace</h1><p>Service status: {status}</p><p>Workspace setup is in progress.</p></main>;
}
