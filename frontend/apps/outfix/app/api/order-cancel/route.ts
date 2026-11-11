import { NextRequest, NextResponse } from 'next/server';
import { cookies } from 'next/headers';

const API = process.env.OUTFIX_API_URL ?? 'http://127.0.0.1:8788';

export async function POST(req: NextRequest) {
  const { order_id } = await req.json().catch(() => ({}));
  if (typeof order_id !== 'string') return NextResponse.json({ error: 'order_id required' }, { status: 400 });
  const token = (await cookies()).get(`outfix_ot_${order_id}`)?.value;
  if (!token) return NextResponse.json({ error: 'not found' }, { status: 404 });
  const res = await fetch(`${API}/api/v1/orders/${order_id}/cancel`, {
    method: 'POST',
    headers: { 'content-type': 'application/json', 'x-order-token': token },
    body: '{}',
  });
  const body = await res.json().catch(() => ({}));
  return NextResponse.json(body, { status: res.status });
}
