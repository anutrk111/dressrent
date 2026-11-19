const API = process.env.API_URL ?? 'http://127.0.0.1:8787';

export async function POST(req: Request) {
  if (req.headers.get('x-csrf') !== '1') {
    return Response.json({ known: false }, { status: 403 });
  }
  let loginId = '';
  try {
    const body = (await req.json()) as { login_id?: unknown };
    if (typeof body.login_id === 'string') loginId = body.login_id;
  } catch {
    return Response.json({ known: false });
  }
  try {
    const response = await fetch(`${API}/api/v1/auth/login-id`, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ login_id: loginId }),
    });
    const body = (await response.json().catch(() => ({}))) as { known?: boolean };
    return Response.json({ known: response.ok && body.known === true });
  } catch {
    return Response.json({ known: false });
  }
}
