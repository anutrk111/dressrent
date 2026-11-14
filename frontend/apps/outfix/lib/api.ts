export const API_URL = process.env.OUTFIX_API_URL ?? 'http://127.0.0.1:8788';

export interface Category {
  id: string; name: string; slug: string; category_type: string;
  icon_url: string | null; banner_url: string | null;
  display_badge: string | null; display_order: number;
}

export interface Product {
  id: string; name: string; slug: string; sku_code: string;
  description: string | null; fabric: string | null; color_primary: string | null;
  gender: string; rental_price_4day_paise: number; rental_price_8day_paise: number;
  retail_price_paise: number; security_deposit_paise: number;
  is_featured: boolean; category_name: string | null; category_slug: string | null;
  thumbnail: string | null; available_sizes: string[];
}

export interface ProductDetail extends Product {
  images: { image_url: string; sort_order: number; is_thumbnail: boolean }[];
}

export interface OrderItem { outfit_id: string; size: string; quantity?: number }

export interface CreateOrderBody {
  customer_name: string; phone: string; email?: string;
  address: string; city: string; state?: string; pincode?: string;
  event_date: string; rental_days: number; items: OrderItem[];
  payment_method?: string; coupon_code?: string;
}

export interface OrderDetail {
  id: string; order_number: string; customer_name: string | null; phone: string | null;
  subtotal_rental_paise: number; security_deposit_total_paise: number;
  discount_paise: number; delivery_fee_paise: number; grand_total_paise: number;
  payment_method: string; payment_status: string; order_status: string;
  address: string | null; city: string | null; created_at: string;
  items: {
    id: string; outfit_id: string; outfit_name: string; size_label: string;
    event_date: string; dispatch_date: string; delivery_date: string;
    return_pickup_date: string; booking_status: string; created_at: string;
  }[];
  shipments: {
    direction: string; courier: string; waybill: string | null;
    status: string; scheduled: string; delivered_at: string | null;
  }[];
  deposits: {
    id: string; order_id: string; booking_id: string; amount_held_paise: number;
    damage_deductions_paise: number; late_delay_deductions_paise: number;
    amount_refunded_paise: number; deduction_reason: string | null;
    refund_status: string; refund_mode: string | null;
    refunded_at: string | null; created_at: string;
  }[];
}

export function imgUrl(u: string | null | undefined): string {
  if (!u) return '/assets/brand/outfix-logo.png';
  if (u.startsWith('http') || u.startsWith('/')) return u;
  return '/' + u;
}

async function req<T>(path: string, init?: RequestInit): Promise<T> {
  const res = await fetch(`${API_URL}${path}`, {
    ...init,
    headers: { 'content-type': 'application/json', ...(init?.headers ?? {}) },
    cache: 'no-store',
  });
  if (!res.ok) {
    const body = await res.json().catch(() => ({}));
    throw new Error(body.message ?? `request failed (${res.status})`);
  }
  return res.json() as Promise<T>;
}

export const api = {
  catalog: (params?: Record<string, string>) => {
    const qs = params ? '?' + new URLSearchParams(params).toString() : '';
    return req<{ products: Product[]; count: number }>(`/api/v1/catalog${qs}`);
  },
  categories: () => req<{ categories: Category[] }>('/api/v1/categories'),
  product: (slug: string) => req<ProductDetail>(`/api/v1/products/${slug}`),
  cancelMyOrder: (id: string) =>
    req<{ id: string; status: string }>('/api/order-cancel', {
      method: 'POST', body: JSON.stringify({ order_id: id }),
    }),
  productReviews: (slug: string) => req<{ reviews: Review[]; avg_rating: number | null; count: number }>(`/api/v1/products/${slug}/reviews`),
  submitReview: (body: { order_id: string; phone: string; rating: number; title?: string; body?: string; occasion?: string; fit?: string }) =>
    req<{ id: string; status: string }>('/api/v1/reviews', { method: 'POST', body: JSON.stringify(body) }),
  validateCoupon: (code: string, subtotal_paise: number) =>
    req<{ code: string; discount_paise: number; discount_type: string }>('/api/v1/coupons/validate', {
      method: 'POST', body: JSON.stringify({ code, subtotal_paise }),
    }),
  lookupOrder: (number: string, phone: string) =>
    req<{ order_id: string; access_token: string }>('/api/v1/orders/lookup', {
      method: 'POST', body: JSON.stringify({ number, phone }),
    }),
  createOrder: (body: CreateOrderBody) =>
    req<{ order_id: string; order_number: string; grand_total_paise: number; demo: boolean; access_token: string }>(
      '/api/v1/orders', { method: 'POST', body: JSON.stringify(body) }),
  order: (id: string, token?: string) =>
    req<OrderDetail>(`/api/v1/orders/${id}`, token ? { headers: { 'x-order-token': token } } : undefined),
};

// Admin bearer token lives only in an HttpOnly SameSite cookie set by
// /api/admin-session — never in browser storage. All admin calls go
// through the /api/admin BFF proxy which attaches the token server-side.
export const adminToken = {
  get: () => null as string | null, // kept for call-site compat; always null
  set: (_t: string) => {},
  clear: async () => { await fetch('/api/admin-session', { method: 'DELETE' }).catch(() => {}); },
};

const ADMIN_PREFIX = '/api/v1/admin';
const UNSAFE = new Set(['POST', 'PUT', 'PATCH', 'DELETE']);

async function adminReq<T>(path: string, init?: RequestInit): Promise<T> {
  const rel = path.startsWith(ADMIN_PREFIX) ? path.slice(ADMIN_PREFIX.length) : path;
  const method = (init?.method ?? 'GET').toUpperCase();
  const res = await fetch(`/api/admin${rel}`, {
    ...init,
    headers: {
      'content-type': 'application/json',
      ...(UNSAFE.has(method) ? { 'x-admin-csrf': '1' } : {}),
      ...(init?.headers ?? {}),
    },
  });
  if (res.status === 401) { await adminToken.clear(); throw new Error('session expired — login again'); }
  if (!res.ok) {
    const body = await res.json().catch(() => ({}));
    throw new Error(body.message ?? `request failed (${res.status})`);
  }
  return res.json() as Promise<T>;
}

export const adminApi = {
  login: async (login_id: string, password: string) => {
    // credentials go to the backend directly; the returned token is stored
    // only in the HttpOnly session cookie via the BFF — never localStorage
    const res = await fetch(`${API_URL}/api/v1/admin/login`, {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ login_id, password }),
    });
    if (!res.ok) {
      const body = await res.json().catch(() => ({}));
      throw new Error(body.message ?? `request failed (${res.status})`);
    }
    const r = await res.json() as { token: string; expires_at: number };
    const s = await fetch('/api/admin-session', {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ token: r.token }),
    });
    if (!s.ok) throw new Error('session could not be established');
    return r;
  },
  dashboard: () => adminReq<{ kpis: Record<string, number>; ops_queue: OpsTask[] }>('/api/v1/admin/dashboard'),
  products: () => adminReq<{ products: AdminProduct[] }>('/api/v1/admin/products'),
  orders: () => adminReq<{ orders: AdminOrder[] }>('/api/v1/admin/orders'),
  deposits: () => adminReq<{ deposits: AdminDeposit[] }>('/api/v1/admin/deposits'),
  setOrderStatus: (id: string, status: string) =>
    adminReq<{ id: string; status: string }>(`/api/v1/admin/orders/${id}/status`, {
      method: 'PATCH', body: JSON.stringify({ status }),
    }),
  settleDeposit: (id: string, body: SettleBody) =>
    adminReq<{ id: string; refund_status: string; amount_refunded_paise: number }>(
      `/api/v1/admin/deposits/${id}/settle`, { method: 'POST', body: JSON.stringify(body) }),
  inventory: () => adminReq<{ units: AdminUnit[] }>('/api/v1/admin/inventory'),
  unitStatus: (id: string, status: 'AVAILABLE' | 'RETIRED') =>
    adminReq<{ id: string; status: string }>(`/api/v1/admin/inventory/${id}/status`, {
      method: 'PATCH', body: JSON.stringify({ status }),
    }),
  orderDetail: (id: string) => adminReq<AdminOrderDetail>(`/api/v1/admin/orders/${id}`),
  cancelOrder: (id: string) =>
    adminReq<{ id: string; status: string }>(`/api/v1/admin/orders/${id}/cancel`, { method: 'POST' }),
  audit: () => adminReq<{ events: AdminAuditEvent[] }>('/api/v1/admin/audit'),
  reviews: () => adminReq<{ reviews: AdminReview[] }>('/api/v1/admin/reviews'),
  alterations: () => adminReq<{ alterations: AdminAlteration[] }>('/api/v1/admin/alterations'),
  createAlteration: (body: { booking_id: string; bust?: number; waist?: number; hip?: number; length?: number; notes?: string }) =>
    adminReq<{ id: string }>('/api/v1/admin/alterations', { method: 'POST', body: JSON.stringify(body) }),
  changePassword: (current_password: string, new_password: string) =>
    adminReq<{ ok: boolean }>('/api/v1/admin/change-password', { method: 'POST', body: JSON.stringify({ current_password, new_password }) }),
  updateAlteration: (id: string, status: string, tailor_notes?: string) =>
    adminReq<{ id: string; status: string }>(`/api/v1/admin/alterations/${id}`, { method: 'PATCH', body: JSON.stringify({ status, tailor_notes }) }),
  moderateReview: (id: string, publish?: boolean, response?: string) =>
    adminReq<{ id: string }>(`/api/v1/admin/reviews/${id}`, { method: 'PATCH', body: JSON.stringify({ publish, response }) }),
  createProduct: (body: AdminProductIn) =>
    adminReq<{ id: string }>(`/api/v1/admin/products`, { method: 'POST', body: JSON.stringify(body) }),
  me: () => adminReq<AdminMe>('/api/v1/admin/me'),
  users: () => adminReq<{ users: AdminUser[] }>('/api/v1/admin/users'),
  userCreate: (body: { login_id: string; password: string; role: string; display_name?: string }) =>
    adminReq<{ id: string }>('/api/v1/admin/users', { method: 'POST', body: JSON.stringify(body) }),
  userUpdate: (id: string, body: { role?: string; is_active?: boolean; display_name?: string }) =>
    adminReq<{ id: string }>(`/api/v1/admin/users/${id}`, { method: 'PATCH', body: JSON.stringify(body) }),
};

export interface AdminUnit {
  id: string; barcode: string | null; size: string; rack: string | null;
  bin: string | null; condition: number; status: string; rentals: number;
  outfit_id: string; outfit: string;
}

export interface AdminOrderDetail {
  id: string; order_number: string; customer: string; phone: string;
  address: string; city: string; pincode: string | null;
  subtotal_paise: number; deposit_paise: number; total_paise: number;
  payment_method: string; payment_status: string; status: string; created_at: string;
  items: { name: string; size: string; event_date: string; dispatch_date: string;
    delivery_date: string; pickup_date: string; status: string }[];
}

export interface AdminProductIn {
  name: string; category_slug: string; sku_code?: string; description?: string;
  fabric?: string; color_primary?: string; gender?: string;
  rental_price_4day_paise: number; rental_price_8day_paise?: number;
  retail_price_paise: number; security_deposit_paise: number;
  is_featured?: boolean; image_urls: string[];
  sizes: { size_label: string; quantity?: number }[]; occasions?: string[];
}

export interface AdminProduct {
  id: string; name: string; slug: string; sku_code: string; color: string | null;
  rental_4day_paise: number; rental_8day_paise: number; retail_paise: number;
  deposit_paise: number; featured: boolean; status: string; category: string;
  thumb: string | null;
}

export interface AdminOrder {
  id: string; order_number: string; customer: string | null; phone: string | null;
  rental_paise: number; deposit_paise: number; total_paise: number;
  payment_status: string; status: string; items: number; created_at: string;
}

export interface AdminDeposit {
  id: string; order_id: string; order_number: string; customer: string | null;
  held_paise: number; damage_paise: number; late_paise: number;
  refunded_paise: number; reason: string | null; status: string;
  mode: string | null; refunded_at: string | null; created_at: string;
}

export interface SettleBody {
  refund_status: 'FULL_REFUND' | 'PARTIAL_REFUND' | 'FORFEITED';
  damage_deductions_paise?: number; late_delay_deductions_paise?: number;
  deduction_reason?: string; refund_mode?: string;
  deductions?: { kind: 'damage' | 'late'; amount_paise: number; label?: string }[];
}

export interface OpsTask {
  order: string; customer: string | null; outfit: string;
  dispatch: string; delivery: string; pickup: string;
}

export interface Review {
  rating: number; title: string | null; body: string | null;
  occasion: string | null; fit: string | null; at: string;
}
export interface AdminReview extends Review {
  id: string; published: boolean; response: string | null;
  outfit: string; slug: string;
}
export interface AdminAlteration {
  id: string; status: string; deadline: string; notes: string | null;
  tailor_notes: string | null; order: string; outfit: string; size: string;
  measurements: { bust: number | null; waist: number | null; hip: number | null; length: number | null };
}
export interface AdminAuditEvent {
  actor: string; action: string; entity: string; entity_id: string;
  detail: Record<string, unknown>; at: string;
}
export interface AdminMe { login_id: string; role: string; permissions: string[] }
export interface AdminUser {
  id: string; login_id: string; display_name: string | null;
  role: string; is_active: boolean; created_at: string;
}
