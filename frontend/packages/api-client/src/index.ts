import type { components } from './schema';
export type Health = components['schemas']['Health'];

export type TokenResponse = components['schemas']['TokenResponse'];
export type MeResponse = components['schemas']['MeResponse'];
export type MemberResponse = components['schemas']['MemberResponse'];

async function post<T>(baseUrl: string, path: string, body: unknown, token?: string): Promise<T> {
  const response = await fetch(`${baseUrl.replace(/\/$/, '')}${path}`, {
    method: 'POST',
    headers: {
      'content-type': 'application/json',
      ...(token ? { authorization: `Bearer ${token}` } : {}),
      ...(baseUrl.startsWith('/') ? { 'x-csrf': '1' } : {})
    },
    body: JSON.stringify(body),
    signal: AbortSignal.timeout(5000)
  });
  const value: unknown = await response.json();
  if (!response.ok) {
    const code = value && typeof value === 'object' && 'code' in value ? String(value.code) : 'REQUEST_FAILED';
    const err = new Error(code) as Error & { fields?: unknown };
    if (value && typeof value === 'object' && 'fields' in value) err.fields = value.fields;
    throw err;
  }
  return value as T;
}

export function requestOtp(baseUrl: string, mobile: string) {
  return post<components['schemas']['ChallengeResponse']>(baseUrl, '/api/v1/auth/otp/request', { mobile });
}
export function verifyOtp(baseUrl: string, challengeId: string, code: string) {
  return post<TokenResponse>(baseUrl, '/api/v1/auth/otp/verify', { challenge_id: challengeId, code });
}
export function refreshSession(baseUrl: string, refreshToken: string) {
  return post<TokenResponse>(baseUrl, '/api/v1/auth/refresh', { refresh_token: refreshToken });
}
export function getMe(baseUrl: string, accessToken: string): Promise<MeResponse> {
  return fetch(`${baseUrl.replace(/\/$/, '')}/api/v1/me`, {
    headers: { authorization: `Bearer ${accessToken}` },
    signal: AbortSignal.timeout(5000),
    cache: 'no-store'
  }).then(async (r) => {
    const value: unknown = await r.json();
    if (!r.ok) throw new Error('UNAUTHENTICATED');
    return value as MeResponse;
  });
}
export function grantBoutiqueMember(baseUrl: string, boutiqueId: string, userId: string, scopes: string[], accessToken: string) {
  return post<MemberResponse>(baseUrl, `/api/v1/boutiques/${boutiqueId}/members`, { user_id: userId, scopes }, accessToken);
}

export async function getHealth(baseUrl: string): Promise<Health> {
  const response = await fetch(`${baseUrl.replace(/\/$/, '')}/healthz`, {
    signal: AbortSignal.timeout(3000),
    cache: 'no-store'
  });
  if (!response.ok) throw new Error('API_UNAVAILABLE');
  const value: unknown = await response.json();
  if (!value || typeof value !== 'object' || !('status' in value) || typeof value.status !== 'string') {
    throw new Error('INVALID_HEALTH_RESPONSE');
  }
  return { status: value.status };
}

export interface CatalogEntry { listing_id: string; category: string; rent_paise: number; deposit_paise: number }
export interface ListingUnit { unit_id: string; size_label: string }
export interface ListingDetail { category: string; rent_paise: number; deposit_paise: number; term_revision: number; commitment_end: string | null; units: ListingUnit[] }
export interface OpenSlot { slot_id: string; kind: string; starts_at: string; ends_at: string; remaining: number }
export interface QuoteItem { unit_id: string; rental_start: string; rental_end: string; delivery_slot_id?: string; delivery_visit_key?: string; pickup_slot_id?: string; pickup_visit_key?: string; delivery_pincode?: string }
export interface OrderItemView { order_item_id: string; state: string; rent_paise: number; deposit_paise: number; rental_start: string; rental_end: string }
export interface OrderView { order_id: string; order_ref: string; state: string; items: number; item_details: OrderItemView[] }
export interface MyOrder { order_id: string; order_ref: string; state: string; item_count: number; created_at: string }

async function req<T>(baseUrl: string, method: string, path: string, token?: string, body?: unknown, idemKey?: string): Promise<T> {
  const response = await fetch(`${baseUrl.replace(/\/$/, '')}${path}`, {
    method,
    headers: {
      'content-type': 'application/json',
      ...(token ? { authorization: `Bearer ${token}` } : {}),
      // BFF proxy (relative baseUrl) requires the CSRF marker on mutations.
      ...(baseUrl.startsWith('/') && method !== 'GET' && method !== 'HEAD' ? { 'x-csrf': '1' } : {}),
      ...(idemKey && method !== 'GET' && method !== 'HEAD' ? { 'idempotency-key': idemKey } : {})
    },
    body: body === undefined ? undefined : JSON.stringify(body),
    signal: AbortSignal.timeout(8000),
    cache: 'no-store'
  });
  const value: unknown = await response.json().catch(() => ({}));
  if (!response.ok) {
    const code = value && typeof value === 'object' && 'code' in value ? String(value.code) : 'REQUEST_FAILED';
    const err = new Error(code) as Error & { fields?: unknown };
    if (value && typeof value === 'object' && 'fields' in value) err.fields = value.fields;
    throw err;
  }
  return value as T;
}

export const getCatalog = (b: string) => req<{ items: CatalogEntry[] }>(b, 'GET', '/api/v1/catalog');
export const getListing = (b: string, id: string) => req<{ detail: ListingDetail }>(b, 'GET', `/api/v1/listings/${id}`);
export const listSlots = (b: string, t: string, kind: 'DELIVERY' | 'PICKUP', days = 14) => req<{ slots: OpenSlot[] }>(b, 'GET', `/api/v1/slots?kind=${kind}&days=${days}`, t);
export const createQuote = (b: string, t: string, items: QuoteItem[], idemKey?: string) => req<{ quote_id: string; total_rent_paise: number; total_deposit_paise: number }>(b, 'POST', '/api/v1/quotes', t, { items }, idemKey);
export const createCheckout = (b: string, t: string, quoteId: string, agreementId: string, idemKey?: string) =>
  req<{ checkout_session_id: string; hold_expires_at: string; server_now: string }>(b, 'POST', '/api/v1/checkout-sessions', t, { quote_id: quoteId, agreement_id: agreementId, agreement_accepted: true }, idemKey);
export const createPaymentOrder = (b: string, t: string, session: string, idemKey?: string) =>
  req<{ payment_id: string; amount_paise: number }>(b, 'POST', `/api/v1/checkout-sessions/${session}/payment-orders`, t, {}, idemKey);
export const getOrder = (b: string, t: string, id: string) => req<OrderView>(b, 'GET', `/api/v1/orders/${id}`, t);
export const myOrders = (b: string, t: string) => req<{ orders: MyOrder[] }>(b, 'GET', '/api/v1/me/orders', t);
export const currentAgreement = (b: string, t: string, kind: 'CUSTOMER' | 'SUPPLIER') =>
  req<{ agreement_id: string; version: string }>(b, 'GET', `/api/v1/agreements/${kind}/current`, t);
export const cancelItem = (b: string, t: string, item: string, idemKey?: string) =>
  req<Record<string, unknown>>(b, 'POST', `/api/v1/order-items/${item}/cancel`, t, {}, idemKey);

export interface BookingPolicy { revision: number; hold_secs: number; horizon_days: number; min_lead_minutes: number; max_rental_days: number | null; provisional: boolean }
export interface OpsReview { id: string; kind: string; subject_id: string; reason: string; state: string; created_at: string }
export interface ReconRow { kind: string; id: string; reference: string; state: string; attempts: number; last_error: string | null; amount_paise: number | null }

export const getBookingPolicy = (b: string, t: string) => req<{ policy: BookingPolicy }>(b, 'GET', '/api/v1/admin/booking-policy', t);
export const updateBookingPolicy = (b: string, t: string, body: Partial<BookingPolicy> & { confirm_decision_id?: string }) =>
  req<{ policy: BookingPolicy }>(b, 'PATCH', '/api/v1/admin/booking-policy', t, body);
export const setPincode = (b: string, t: string, pincode: string, active: boolean, cityId?: string) =>
  req<{ flagged_commitments: number }>(b, 'PUT', `/api/v1/admin/pincodes/${pincode}`, t, { active, city_id: cityId });
export const setSlotCapacity = (b: string, t: string, slot: string, capacity: number) =>
  req<Record<string, unknown>>(b, 'PATCH', `/api/v1/admin/slots/${slot}`, t, { capacity });
export const createSlotTemplate = (b: string, t: string, body: { city_id: string; kind: string; start_time: string; end_time: string }) =>
  req<{ slot_template_id: string }>(b, 'POST', '/api/v1/admin/slot-templates', t, body);
export const setSlotTemplateActive = (b: string, t: string, id: string, active: boolean) =>
  req<Record<string, unknown>>(b, 'PUT', `/api/v1/admin/slot-templates/${id}`, t, { active });
export const listOpsReviews = (b: string, t: string, all = false) =>
  req<{ reviews: OpsReview[] }>(b, 'GET', `/api/v1/admin/ops-reviews${all ? '?all=true' : ''}`, t);
export const resolveOpsReview = (b: string, t: string, id: string) =>
  req<Record<string, unknown>>(b, 'POST', `/api/v1/admin/ops-reviews/${id}/resolve`, t, {});
export const financeReconciliation = (b: string, t: string) =>
  req<{ items: ReconRow[] }>(b, 'GET', '/api/v1/finance/reconciliation', t);
export const reconcileRefund = (b: string, t: string, refund: string) =>
  req<Record<string, unknown>>(b, 'POST', `/api/v1/refunds/${refund}/reconcile`, t, {});
export const reservePayout = (b: string, t: string, settlement: string, amountPaise: number, businessRef: string) =>
  req<{ payout_id: string }>(b, 'POST', `/api/v1/settlements/${settlement}/payouts`, t, { amount_paise: amountPaise, business_ref: businessRef });
export const assignTask = (b: string, t: string, body: { kind: string; order_item_id?: string; unit_id?: string; visit_id?: string; assigned_to: string }) =>
  req<{ task_id: string }>(b, 'POST', '/api/v1/staff-tasks', t, body);

export interface MyTask { task_id: string; kind: string; state: string; order_item_id: string | null; unit_id: string | null; visit_id: string | null; notes: string | null; created_at: string }
export const myTasks = (b: string, t: string) => req<{ tasks: MyTask[] }>(b, 'GET', '/api/v1/me/staff-tasks', t);
export const myPartner = (b: string, t: string) => req<{ partner: Record<string, unknown> }>(b, 'GET', '/api/v1/me/partner', t);
export const completeTask = (b: string, t: string, id: string, toCustody: string) =>
  req<Record<string, unknown>>(b, 'POST', `/api/v1/staff-tasks/${id}/complete`, t, { to_custody: toCustody });
export * from './bff.ts';

export const requestTransferOtp = (b: string, t: string, task: string, toCustody: string) =>
  req<{ challenge_id: string; expires_at: string }>(b, 'POST', `/api/v1/staff-tasks/${task}/transfer-otp`, t, { to_custody: toCustody });
export const completeTaskWithOtp = (b: string, t: string, task: string, toCustody: string, challengeId: string, otpCode: string) =>
  req<Record<string, unknown>>(b, 'POST', `/api/v1/staff-tasks/${task}/complete`, t, { to_custody: toCustody, otp_challenge_id: challengeId, otp_code: otpCode });

export interface UploadIntentResult { media_id: string; url: string; expires_at: string }
export const createUploadIntent = (b: string, t: string, purpose: string, mime: string, sizeBytes: number) =>
  req<UploadIntentResult>(b, 'POST', '/api/v1/media/upload-intents', t, { purpose, declared_mime: mime, size_bytes: sizeBytes });
export const finalizeMedia = (b: string, t: string, id: string) =>
  req<{ media_id: string; state: string }>(b, 'POST', `/api/v1/media/${id}/finalize`, t, {});
export const createPartnerApplication = (b: string, t: string, body: { kind: 'INDIVIDUAL' | 'BOUTIQUE'; boutique_name?: string; documents: string[] }) =>
  req<{ application_id: string }>(b, 'POST', '/api/v1/partner-applications', t, body);
export const createListingApplication = (b: string, t: string, body: { partner_profile_id: string; category_id: string; evidence: string[] }) =>
  req<{ application_id: string }>(b, 'POST', '/api/v1/listing-applications', t, body);
export const submitEvidence = (b: string, t: string, application: string, mediaIds: string[]) =>
  req<Record<string, unknown>>(b, 'POST', `/api/v1/listing-applications/${application}/evidence`, t, { evidence: mediaIds });
export const acceptOffer = (b: string, t: string, offer: string) =>
  req<Record<string, unknown>>(b, 'POST', `/api/v1/offers/${offer}/acceptances`, t, {});
export const submitIdentity = (b: string, t: string, mediaId: string, purpose: 'SUPPLIER_APPLICATION' | 'CUSTOMER_BOOKING', orderId?: string, idemKey?: string) =>
  req<Record<string, unknown>>(b, 'POST', '/api/v1/me/identity-submissions', t, { purpose, media_id: mediaId, ...(orderId ? { order_id: orderId } : {}) }, idemKey);

// Full upload: intent -> PUT bytes to signed URL -> finalize. Returns the
// finalized media id; caller must still attach it to an application.
export type UploadPurpose =
  | 'IDENTITY_DOCUMENT' | 'LISTING_EVIDENCE' | 'TRANSFER_EVIDENCE'
  | 'INSPECTION_EVIDENCE' | 'PROFILE' | 'TRYON_INPUT' | 'CATALOG_PUBLIC';
export async function uploadMedia(
  base: string, token: string, purpose: UploadPurpose, bytes: Uint8Array, mime: string,
): Promise<string> {
  if (bytes.byteLength === 0 || bytes.byteLength > 10 * 1024 * 1024) throw new Error('IMAGE_SIZE_INVALID');
  if (!['image/jpeg', 'image/png', 'image/webp'].includes(mime)) throw new Error('IMAGE_TYPE_INVALID');
  const intent = await createUploadIntent(base, token, purpose, mime, bytes.byteLength);
  const put = await fetch(`${base.replace(/\/$/, '')}${intent.url}`, {
    method: 'PUT',
    headers: { 'content-type': mime, ...(base.startsWith('/') ? { 'x-csrf': '1' } : {}) },
    body: bytes as unknown as BodyInit,
    signal: AbortSignal.timeout(30000),
  });
  if (!put.ok) throw new Error('UPLOAD_FAILED');
  await finalizeMedia(base, token, intent.media_id);
  return intent.media_id;
}

export const getAgreement = (b: string, t: string, id: string) =>
  req<{ kind: string; version: string; body: string; body_hash: string; effective_at: string }>(b, 'GET', `/api/v1/agreements/${id}`, t);

export interface OpsMetrics { open_reviews: number; recon_queue: number; pending_partner_applications: number; pending_identity_submissions: number; pending_listing_applications: number; tasks_due_today: number }
export const getOpsMetrics = (b: string, t: string) => req<OpsMetrics>(b, 'GET', '/api/v1/admin/metrics', t);

export type OpsOverviewVisit = components['schemas']['OverviewVisit'];
export type OpsOverviewTask = components['schemas']['OverviewTask'];
export type OpsOverviewCleaning = components['schemas']['OverviewCleaning'];
export type OpsOverviewCommitment = components['schemas']['OverviewCommitment'];
export type OpsOverviewRenewal = components['schemas']['OverviewRenewal'];
export interface OpsOverview {
  generated_at: string;
  upcoming_deliveries: OpsOverviewVisit[];
  upcoming_deliveries_total: number;
  pickup_backlog: OpsOverviewVisit[];
  pickup_backlog_total: number;
  overdue_tasks: OpsOverviewTask[];
  overdue_tasks_total: number;
  cleaning_open: OpsOverviewCleaning[];
  identity_pending: number;
  identity_oldest_pending_at: string | null;
  expiring_commitments: OpsOverviewCommitment[];
  pending_renewals: OpsOverviewRenewal[];
}
export interface OpsOverviewResponse { overview: OpsOverview; request_id: string }
export const getOpsOverview = (b: string, t: string) => req<OpsOverviewResponse>(b, 'GET', '/api/v1/admin/ops-overview', t);

export interface StaffTask { id: string; kind: string; state: string; order_item_id: string | null; unit_id: string | null; visit_id: string | null; assigned_to: string | null; notes: string | null; created_at: string }
export interface StaffUser { id: string; mobile: string; display_name: string | null }
export interface CleaningJob { id: string; cleaner_name: string; state: string; items: number; dispatched_at: string | null; returned_at: string | null }
export interface Visit { id: string; slot_id: string; kind: string; state: string; item_refcount: number }
export const listStaffTasks = (b: string, t: string, state?: string, kind?: string) =>
  req<{ tasks: StaffTask[] }>(b, 'GET', `/api/v1/admin/staff-tasks${state || kind ? `?${state ? `state=${state}` : ''}${state && kind ? '&' : ''}${kind ? `kind=${kind}` : ''}` : ''}`, t);
export const listStaff = (b: string, t: string) => req<{ staff: StaffUser[] }>(b, 'GET', '/api/v1/admin/staff', t);
export const listCleaningJobs = (b: string, t: string) => req<{ jobs: CleaningJob[] }>(b, 'GET', '/api/v1/admin/cleaning-jobs', t);
export const listVisits = (b: string, t: string) => req<{ visits: Visit[] }>(b, 'GET', '/api/v1/admin/visits', t);

export interface RefundItem { id: string; business_ref: string; payment_id: string; amount_paise: number; reason: string; state: string; provider_refund_id: string | null; created_at: string }
export interface PayoutItem { id: string; business_ref: string; owner_id: string; settlement_id: string | null; amount_paise: number; state: string; provider_payout_id: string | null; created_at: string }
export interface SettlementItem { id: string; order_item_id: string; owner_id: string; owner_share_paise: number; company_share_paise: number; deductions_paise: number; owner_payable_paise: number; state: string; created_at: string }
export interface AdminOrder { id: string; order_ref: string; user_id: string; state: string; created_at: string }
export const listRefunds = (b: string, t: string, state?: string) => req<{ refunds: RefundItem[] }>(b, 'GET', `/api/v1/admin/refunds${state ? `?state=${state}` : ''}`, t);
export const listPayouts = (b: string, t: string, state?: string) => req<{ payouts: PayoutItem[] }>(b, 'GET', `/api/v1/admin/payouts${state ? `?state=${state}` : ''}`, t);
export const listSettlements = (b: string, t: string, state?: string) => req<{ settlements: SettlementItem[] }>(b, 'GET', `/api/v1/admin/settlements${state ? `?state=${state}` : ''}`, t);
export const listAdminOrders = (b: string, t: string, state?: string) => req<{ orders: AdminOrder[] }>(b, 'GET', `/api/v1/admin/orders${state ? `?state=${state}` : ''}`, t);

export interface AdminOrderDetailItem { id: string; unit_serial: string | null; garment_name: string | null; size_label: string | null; rental_start: string | null; rental_end: string | null; rent_paise: number; deposit_paise: number; state: string; delivery_visit_id: string | null; pickup_visit_id: string | null }
export interface AdminOrderDetailVisit { id: string; kind: string; state: string; slot_start: string | null; slot_end: string | null; city_name: string | null; item_refcount: number }
export interface AdminOrderDetailPayment { id: string; amount_paise: number; state: string; provider: string | null; verified_by: string | null; captured_at: string | null; created_at: string }
export interface AdminOrderDetailTimelineEntry { at: string; summary: string }
export interface AdminOrderDetail { id: string; order_ref: string; state: string; created_at: string; user_id: string; customer_mobile_masked: string | null; items: AdminOrderDetailItem[]; visits: AdminOrderDetailVisit[]; payments: AdminOrderDetailPayment[]; timeline: AdminOrderDetailTimelineEntry[] }
export interface PaymentReportRow { id: string; order_ref: string | null; user_id: string; customer_mobile_masked: string | null; amount_paise: number; state: string; provider: string | null; verified_by: string | null; captured_at: string | null; created_at: string }
export const getPaymentReport = (b: string, t: string, f?: { from?: string; to?: string; state?: string; provider?: string; order?: string; limit?: number; cursor_at?: string; cursor_id?: string }) => {
  const q = new URLSearchParams();
  if (f?.from) q.set('from', f.from); if (f?.to) q.set('to', f.to);
  if (f?.state) q.set('state', f.state); if (f?.provider) q.set('provider', f.provider);
  if (f?.order) q.set('order', f.order); if (f?.limit) q.set('limit', String(f.limit));
  if (f?.cursor_at) q.set('cursor_at', f.cursor_at); if (f?.cursor_id) q.set('cursor_id', f.cursor_id);
  const qs = q.toString();
  return req<{ payments: PaymentReportRow[]; request_id: string }>(b, 'GET', `/api/v1/admin/payment-report${qs ? `?${qs}` : ''}`, t);
};
export interface WorkerHeartbeatRow { worker_id: string; loop_kind: string; last_tick_at: string }
export interface WorkerHealth { heartbeats: WorkerHeartbeatRow[]; outbox_pending: number; outbox_processing: number; outbox_dead: number; scheduled_pending: number; oldest_pending_at: string | null; provider_commands_pending: number; provider_commands_unknown: number; payment_events_unprocessed: number; alerts: string[]; controls: [string, boolean][] }
export interface WorkerQueueRow { id: string; kind: string; state: string; attempts: number; age_seconds: number; last_error: string | null }
export const getWorkerHealth = (b: string, t: string) => req<{ health: WorkerHealth; request_id: string }>(b, 'GET', '/api/v1/admin/workers/health', t);
export const getWorkerQueue = (b: string, t: string, state?: string) => req<{ items: WorkerQueueRow[]; request_id: string }>(b, 'GET', `/api/v1/admin/workers/queue${state ? `?state=${state}` : ''}`, t);
export const workerPause = (b: string, t: string, scope: string, reason: string) => req(b, 'POST', '/api/v1/admin/workers/pause', t, { scope, reason });
export const workerResume = (b: string, t: string, scope: string) => req(b, 'POST', '/api/v1/admin/workers/resume', t, { scope, reason: '' });
export const workerDlqRetry = (b: string, t: string, id: string, reason: string) => req(b, 'POST', `/api/v1/admin/workers/dead-letters/${id}/retry`, t, { reason });
export interface LandingSection { key: string; payload: Record<string, unknown>; status: string; version: number; updated_at: string }
export interface LandingSectionVersion { version: number; payload: Record<string, unknown>; status: string; created_at: string }
export const listLanding = (b: string, t: string) => req<{ sections: LandingSection[]; request_id: string }>(b, 'GET', '/api/v1/admin/landing', t);
export const saveLanding = (b: string, t: string, key: string, payload: Record<string, unknown>, expected_version: number) => req(b, 'PUT', `/api/v1/admin/landing/${key}`, t, { payload, expected_version });
export const setLandingStatus = (b: string, t: string, key: string, status: string) => req(b, 'POST', `/api/v1/admin/landing/${key}/status`, t, { status });
export const listLandingVersions = (b: string, t: string, key: string) => req<{ versions: LandingSectionVersion[]; request_id: string }>(b, 'GET', `/api/v1/admin/landing/${key}/versions`, t);
export const rollbackLanding = (b: string, t: string, key: string, version: number, reason: string) => req(b, 'POST', `/api/v1/admin/landing/${key}/rollback`, t, { version, reason });
export const getPublicLanding = (b: string) => req<{ sections: Record<string, Record<string, unknown>> }>(b, 'GET', '/api/v1/public/landing', '');
export interface DressBooking { id: string; dress_id: string; name: string; size: string; qty: number; start_date: string; end_date: string; source: 'website' | 'desk' }
export const createDressBooking = (b: string, body: { dress_id: string; name: string; size: string; qty: number; start_date: string; end_date: string }) =>
  req<{ id: string }>(b, 'POST', '/api/v1/public/dress-bookings', '', body);
export const createDeskBooking = (b: string, t: string, body: { name: string; size: string; qty: number; start_date: string; end_date: string }) =>
  req<{ id: string }>(b, 'POST', '/api/v1/admin/dress-bookings', t, body);
export const listDressBookings = (b: string, t: string) => req<{ bookings: DressBooking[] }>(b, 'GET', '/api/v1/admin/dress-bookings', t);
export interface UnitCalendarEntry { kind: string; state: string; range_start: string | null; range_end: string | null; detail: string | null }
export const getUnitCalendar = (b: string, t: string, unit: string, from: string, to: string) =>
  req<{ entries: UnitCalendarEntry[]; request_id: string }>(b, 'GET', `/api/v1/admin/units/${unit}/calendar?from=${encodeURIComponent(from)}&to=${encodeURIComponent(to)}`, t);
export const getAdminOrder = (b: string, t: string, id: string) => req<{ order: AdminOrderDetail | null; request_id: string }>(b, 'GET', `/api/v1/admin/orders/${id}`, t);

export interface PartnerApplication { id: string; applicant_user_id: string; kind: string; boutique_name: string | null; state: string; revision: number; decision_reason: string | null; created_at: string; decided_at: string | null }
export interface IdentitySubmission { id: string; user_id: string; purpose: string; revision: number; media_id: string | null; status: string; trigger_order_id: string | null; created_at: string }
export const listPartnerApplications = (b: string, t: string, state?: string) => req<{ applications: PartnerApplication[] }>(b, 'GET', `/api/v1/admin/partner-applications${state ? `?state=${state}` : ''}`, t);
export const listIdentitySubmissions = (b: string, t: string, status?: string) => req<{ submissions: IdentitySubmission[] }>(b, 'GET', `/api/v1/admin/identity-submissions${status ? `?status=${status}` : ''}`, t);
export const decidePartnerApplication = (b: string, t: string, id: string, decision: string, reason?: string) =>
  req<Record<string, unknown>>(b, 'POST', `/api/v1/partner-applications/${id}/decisions`, t, { decision, ...(reason ? { reason } : {}) });
export const decideIdentity = (b: string, t: string, id: string, decision: string, reason?: string) =>
  req<Record<string, unknown>>(b, 'POST', `/api/v1/identity-submissions/${id}/decisions`, t, { decision, ...(reason ? { reason } : {}) });

export interface ListingApplication { id: string; partner_profile_id: string; category_id: string; submitted_by: string; state: string; revision: number; evidence_count: number; created_at: string }
export interface Offer { id: string; application_id: string; version: number; rent_paise: number; deposit_paise: number; owner_share_bps: number; daily_late_paise: number; min_commitment_days: number; expires_at: string; state: string; created_at: string }
export interface ValuationReport { id: string; application_id: string; version: number; valuation_paise: number; condition_report_id: string | null; created_by: string; created_at: string }
export interface ListingApplicationDetail { id: string; partner_profile_id: string; partner_display_name: string; partner_type: string; category_id: string; category_name: string; submitted_by: string; state: string; revision: number; evidence: unknown[] | Record<string, unknown>; valuations: ValuationReport[]; offers: Offer[]; created_at: string }
export const listListingApplications = (b: string, t: string, state?: string) => req<{ applications: ListingApplication[] }>(b, 'GET', `/api/v1/admin/listing-applications${state ? `?state=${state}` : ''}`, t);
export const getListingApplication = (b: string, t: string, id: string) => req<{ application: ListingApplicationDetail }>(b, 'GET', `/api/v1/admin/listing-applications/${id}`, t);
export const listOffers = (b: string, t: string, state?: string) => req<{ offers: Offer[] }>(b, 'GET', `/api/v1/admin/offers${state ? `?state=${state}` : ''}`, t);
export const decideEvidence = (b: string, t: string, appId: string, decision: string, reason?: string) =>
  req<Record<string, unknown>>(b, 'POST', `/api/v1/listing-applications/${appId}/evidence-decisions`, t, { decision, ...(reason ? { reason } : {}) });
export const createValuation = (b: string, t: string, appId: string, body: Record<string, unknown>) =>
  req<Record<string, unknown>>(b, 'POST', `/api/v1/listing-applications/${appId}/valuations`, t, body);
export const createOffer = (b: string, t: string, appId: string, body: Record<string, unknown>) =>
  req<Record<string, unknown>>(b, 'POST', `/api/v1/listing-applications/${appId}/offers`, t, body);

export interface AdminListing { id: string; application_id: string; partner_profile_id: string; category_id: string; publication_state: string; rent_paise: number | null; deposit_paise: number | null; owner_share_bps: number | null; created_at: string }
export interface Unit { id: string; variant_id: string; serial: string; custody: string; readiness: string; condition_revision: number; created_at: string }
export const listAdminListings = (b: string, t: string, state?: string) => req<{ listings: AdminListing[] }>(b, 'GET', `/api/v1/admin/listings${state ? `?state=${state}` : ''}`, t);
export const listUnits = (b: string, t: string, readiness?: string) => req<{ units: Unit[] }>(b, 'GET', `/api/v1/admin/units${readiness ? `?readiness=${readiness}` : ''}`, t);
export interface UnitOccupancy { kind: string; state: string; occupied_range: string; holder_type: string }
export interface UnitDetail { id: string; variant_id: string; listing_id: string; serial: string; custody: string; readiness: string; condition_revision: number; occupancy: UnitOccupancy[]; created_at: string }
export const getUnit = (b: string, t: string, id: string) => req<{ unit: UnitDetail }>(b, 'GET', `/api/v1/admin/units/${id}`, t);
export const createVariant = (b: string, t: string, body: { listing_id: string; size_label: string; measurements: Record<string, unknown> }) =>
  req<{ variant_id: string }>(b, 'POST', '/api/v1/admin/variants', t, body);
export const createUnit = (b: string, t: string, body: { variant_id: string; serial: string }) =>
  req<{ unit_id: string }>(b, 'POST', '/api/v1/admin/units', t, body);
export const updateUnit = (b: string, t: string, id: string, body: { readiness?: string; custody?: string }) =>
  req<Record<string, unknown>>(b, 'PATCH', `/api/v1/admin/units/${id}`, t, body);
export const createUnitBlock = (b: string, t: string, unit: string, range: string, reason: string) =>
  req<Record<string, unknown>>(b, 'POST', `/api/v1/units/${unit}/blocks`, t, { range, reason });
export const getUnitCustody = (b: string, t: string, unit: string) => req<{ chain: { event: string; at: string; actor: string }[] }>(b, 'GET', `/api/v1/units/${unit}/custody`, t);
export const decidePublication = (b: string, t: string, appId: string, approve: boolean, reason?: string) =>
  req<Record<string, unknown>>(b, 'POST', `/api/v1/listing-applications/${appId}/publication-decisions`, t, { approve, ...(reason ? { reason } : {}) });

export interface AdminCity { id: string; name: string; timezone: string; active: boolean }
export interface Pincode { id: string; city_id: string; city_name: string; pincode: string; active: boolean }
export interface SlotTemplate { id: string; city_id: string; city_name: string; kind: string; start_time: string; end_time: string; active: boolean }
export interface SlotInstance { id: string; city_id: string; city_name: string; kind: string; start_at: string; end_at: string; capacity: number; reserved_count: number; confirmed_count: number }
export const listCities = (b: string, t: string) => req<{ cities: AdminCity[] }>(b, 'GET', '/api/v1/admin/cities', t);
export const listPincodes = (b: string, t: string) => req<{ pincodes: Pincode[] }>(b, 'GET', '/api/v1/admin/pincodes', t);
export const listSlotTemplates = (b: string, t: string) => req<{ templates: SlotTemplate[] }>(b, 'GET', '/api/v1/admin/slot-templates', t);
export const listSlotInstances = (b: string, t: string) => req<{ instances: SlotInstance[] }>(b, 'GET', '/api/v1/admin/slot-instances', t);

export interface Inspection { id: string; order_item_id: string; inspector_id: string; outcome: string; deduction_paise: number; deduction_count: number; evidence_count: number; notes: string | null; created_at: string }
export const listInspections = (b: string, t: string, outcome?: string) => req<{ inspections: Inspection[] }>(b, 'GET', `/api/v1/admin/inspections${outcome ? `?outcome=${outcome}` : ''}`, t);
export const recordInspection = (b: string, t: string, itemId: string, body: { outcome: string; evidence?: string[]; deductions: { component: string; paise: number }[] }) =>
  req<{ inspection_id: string }>(b, 'POST', `/api/v1/order-items/${itemId}/inspections`, t, { evidence: [], ...body });

export interface AgreementVersion { id: string; kind: string; version: string; effective_at: string }
export interface PolicyVersion { id: string; policy_key: string; revision: number; scope: string; effective_at: string; provisional: boolean }
export interface Renewal { id: string; commitment_id: string; actor_user_id: string; state: string; requested_at: string; decided_at: string | null }
export const listAgreementVersions = (b: string, t: string) => req<{ agreements: AgreementVersion[] }>(b, 'GET', '/api/v1/admin/agreements', t);
export const listPolicyVersions = (b: string, t: string) => req<{ versions: PolicyVersion[] }>(b, 'GET', '/api/v1/admin/policy-versions', t);
export const listRenewals = (b: string, t: string, state?: string) => req<{ renewals: Renewal[] }>(b, 'GET', `/api/v1/admin/renewals${state ? `?state=${state}` : ''}`, t);

export interface TryonSession { id: string; user_id: string; listing_id: string | null; state: string; retention_until: string; created_at: string }
export interface AdminNotification { id: string; recipient_user_id: string; channel: string; template_key: string; state: string; created_at: string; sent_at: string | null }
export interface NotificationTemplate { id: string; key: string; channel: string; active: boolean }
export const listTryonSessions = (b: string, t: string, state?: string) => req<{ sessions: TryonSession[] }>(b, 'GET', `/api/v1/admin/tryon-sessions${state ? `?state=${state}` : ''}`, t);
export const listNotifications = (b: string, t: string, state?: string) => req<{ notifications: AdminNotification[] }>(b, 'GET', `/api/v1/admin/notifications${state ? `?state=${state}` : ''}`, t);
export const listNotificationTemplates = (b: string, t: string) => req<{ templates: NotificationTemplate[] }>(b, 'GET', '/api/v1/admin/notification-templates', t);

export interface Category { id: string; parent_id: string | null; name: string; measurement_rules: Record<string, unknown> }
export interface Design { id: string; category_id: string; category_name: string; name: string }
export interface Variant { id: string; listing_id: string; size_label: string; measurements: Record<string, unknown> }
export const listCategories = (b: string, t: string) => req<{ categories: Category[] }>(b, 'GET', '/api/v1/admin/categories', t);
export const createCategory = (b: string, t: string, body: { name: string; parent_id?: string; measurement_rules: Record<string, unknown> }) =>
  req<{ category_id: string }>(b, 'POST', '/api/v1/admin/categories', t, body);
export const updateCategory = (b: string, t: string, id: string, body: { name?: string; parent_id?: string | null; measurement_rules?: Record<string, unknown> }) =>
  req<Record<string, unknown>>(b, 'PATCH', `/api/v1/admin/categories/${id}`, t, body);
export const createDesign = (b: string, t: string, body: { category_id: string; name: string }) =>
  req<{ design_id: string }>(b, 'POST', '/api/v1/admin/designs', t, body);
export const updateDesign = (b: string, t: string, id: string, name: string) =>
  req<Record<string, unknown>>(b, 'PATCH', `/api/v1/admin/designs/${id}`, t, { name });
export interface AdminListingDetail { id: string; application_id: string; partner_profile_id: string; partner_display_name: string; category_name: string; publication_state: string; rent_paise: number | null; deposit_paise: number | null; owner_share_bps: number | null; commitment_end: string | null; variant_count: number; unit_count: number; created_at: string }
export const getAdminListing = (b: string, t: string, id: string) => req<{ listing: AdminListingDetail }>(b, 'GET', `/api/v1/admin/listings/${id}`, t);
export const updateListingState = (b: string, t: string, id: string, action: 'PAUSE' | 'RESUME' | 'SUSPEND') =>
  req<{ publication_state: string }>(b, 'PATCH', `/api/v1/admin/listings/${id}`, t, { action });
export const listDesigns = (b: string, t: string) => req<{ designs: Design[] }>(b, 'GET', '/api/v1/admin/designs', t);
export const listVariants = (b: string, t: string) => req<{ variants: Variant[] }>(b, 'GET', '/api/v1/admin/variants', t);

export interface AdminUserBinding { id: string; role_key: string; city_id: string | null; city_name: string | null }
export interface AdminUser { id: string; mobile: string; display_name: string | null; status: string; is_admin: boolean; login_id: string | null; password_must_change: boolean; roles: string[]; bindings: AdminUserBinding[]; created_at: string }
export interface RoleBinding { id: string; user_id: string; user_label: string; role_key: string; city_name: string | null; boutique_id: string | null; granted_by: string | null; created_at: string }
export interface Role { key: string; description: string; permission_count: number; member_count: number; permission_keys: string[] }
export interface AuditEvent { id: string; actor_id: string | null; event_type: string; aggregate_id: string | null; created_at: string }
export const listAdminUsers = (b: string, t: string) => req<{ users: AdminUser[] }>(b, 'GET', '/api/v1/admin/users', t);
export const listRoleBindings = (b: string, t: string) => req<{ bindings: RoleBinding[] }>(b, 'GET', '/api/v1/admin/role-bindings', t);
export const listRoles = (b: string, t: string) => req<{ roles: Role[] }>(b, 'GET', '/api/v1/admin/roles', t);
export const listAuditEvents = (b: string, t: string, eventType?: string) => req<{ events: AuditEvent[] }>(b, 'GET', `/api/v1/admin/audit-events${eventType ? `?event_type=${eventType}` : ''}`, t);

// Staff account lifecycle (users.manage).
export interface UserGrant { role_key: string; city_id?: string; reason?: string }
export const createUser = (b: string, t: string, body: { mobile: string; display_name?: string; login_id: string; temp_password: string; grants: UserGrant[]; confirm_existing?: boolean }, idemKey?: string) =>
  req<{ user_id: string; promoted: boolean }>(b, 'POST', '/api/v1/admin/users', t, body, idemKey);
export const updateUser = (b: string, t: string, id: string, body: { display_name?: string; login_id?: string }) =>
  req<Record<string, unknown>>(b, 'PATCH', `/api/v1/admin/users/${id}`, t, body);
export const resetUserPassword = (b: string, t: string, id: string, tempPassword: string, idemKey?: string) =>
  req<Record<string, unknown>>(b, 'POST', `/api/v1/admin/users/${id}/password-reset`, t, { temp_password: tempPassword }, idemKey);
export const suspendUser = (b: string, t: string, id: string, reason?: string) =>
  req<Record<string, unknown>>(b, 'POST', `/api/v1/admin/users/${id}/suspend`, t, reason ? { reason } : {});
export const reactivateUser = (b: string, t: string, id: string) =>
  req<Record<string, unknown>>(b, 'POST', `/api/v1/admin/users/${id}/reactivate`, t, {});
export const grantRole = (b: string, t: string, id: string, grant: UserGrant) =>
  req<{ binding_id: string }>(b, 'POST', `/api/v1/admin/users/${id}/roles`, t, grant);
export const revokeRoleBinding = (b: string, t: string, bindingId: string, body?: { reason?: string }) =>
  req<Record<string, unknown>>(b, 'DELETE', `/api/v1/admin/role-bindings/${bindingId}`, t, body ?? {});
export const changeMyPassword = (b: string, t: string, currentPassword: string, newPassword: string) =>
  req<TokenResponse>(b, 'POST', '/api/v1/me/password', t, { current_password: currentPassword, new_password: newPassword });

// Direct (non-BFF) staff login helpers — used by the mobile app.
export const passwordLogin = (baseUrl: string, loginId: string, password: string) =>
  post<TokenResponse>(baseUrl, '/api/v1/auth/password-login', { login_id: loginId, password });
export const completePasswordChange = (baseUrl: string, changeToken: string, newPassword: string) =>
  post<TokenResponse>(baseUrl, '/api/v1/auth/password-change', { change_token: changeToken, new_password: newPassword });

export const requestTryon = (b: string, t: string, sourceMediaId: string, listingId?: string, idemKey?: string) =>
  req<{ session_id: string; state: string }>(b, 'POST', '/api/v1/tryon', t, { source_media_id: sourceMediaId, ...(listingId ? { listing_id: listingId } : {}) }, idemKey);
export const getTryon = (b: string, t: string, id: string) =>
  req<{ state: string }>(b, 'GET', `/api/v1/tryon/${id}`, t);

export interface SessionStatus { session_id: string; state: string; order_id: string | null; payment_state: string | null; server_now: string }
export const getCheckoutSession = (b: string, t: string, id: string) =>
  req<SessionStatus>(b, 'GET', `/api/v1/checkout-sessions/${id}`, t);

export interface DownloadIntent { media_id: string; url: string; expires_at: string }
export const downloadIntent = (b: string, t: string, mediaId: string) =>
  req<DownloadIntent>(b, 'POST', `/api/v1/media/${mediaId}/download-intent`, t, {});

/// A2: same-origin internal redirect target — rejects protocol-relative,
/// backslash, control-character, percent-encoded and absolute URLs.
export function safeInternalPath(next: string | null): string | null {
  if (!next || next.length > 512) return null;
  let decoded: string;
  try { decoded = decodeURIComponent(next); } catch { return null; }
  // Reject if decoding produced anything suspicious, and reject double-encoded tricks.
  if (!/^\/(?!\/)[^\s\\<>%"']*$/.test(decoded)) return null;
  return next;
}

/// D1: one idempotency key per logical user intent — stable across retries
/// of the SAME intent, distinct across operations. Callers key by intent id.
const intentKeys = new Map<string, string>();
export function idemKeyFor(intent: string): string {
  let k = intentKeys.get(intent);
  if (!k) { k = crypto.randomUUID(); intentKeys.set(intent, k); }
  return k;
}
export function idemKeyReset(intent: string): void { intentKeys.delete(intent); }


/** Indian service-date for an actual backend slot instant. */
export function istCalendarDate(instant: string): string {
  const d = new Date(instant);
  if (!Number.isFinite(d.getTime())) throw new Error('INVALID_SLOT_TIME');
  const parts = new Intl.DateTimeFormat('en-GB', {
    timeZone: 'Asia/Kolkata', year: 'numeric', month: '2-digit', day: '2-digit'
  }).formatToParts(d);
  const part = (name: string) => parts.find((p) => p.type === name)?.value ?? '';
  return part('year') + '-' + part('month') + '-' + part('day');
}

/** Rental endpoints come from selected delivery/pickup slots, not invented midnight times. */
export function rentalWindowFromSlots(
  delivery: { starts_at: string; ends_at: string },
  pickup: { starts_at: string; ends_at: string },
  startDay: string, endDay: string,
): { rental_start: string; rental_end: string } {
  if (istCalendarDate(delivery.starts_at) !== startDay || istCalendarDate(pickup.starts_at) !== endDay) {
    throw new Error('SLOT_DATE_MISMATCH');
  }
  const start = new Date(delivery.starts_at).getTime();
  const end = new Date(pickup.ends_at).getTime();
  if (!Number.isFinite(start) || !Number.isFinite(end) || end <= start) throw new Error('INVALID_RANGE');
  return { rental_start: new Date(start).toISOString(), rental_end: new Date(end).toISOString() };
}

// ── Admin analytics ──────────────────────────────────────────────────────────
export interface AnalyticsQuery {
  from: string;
  to: string;
  city?: string;          // city UUID | 'unassigned' | omitted = all
  compare?: boolean;
  partner_type?: 'INDIVIDUAL' | 'BOUTIQUE' | 'COMPANY';
}
/// Shared querystring builder — pure + testable.
export function analyticsQs(q: AnalyticsQuery): string {
  const p = new URLSearchParams();
  p.set('from', q.from);
  p.set('to', q.to);
  if (q.city && q.city !== 'all') p.set('city', q.city);
  if (q.compare) p.set('compare', 'true');
  if (q.partner_type) p.set('partner_type', q.partner_type);
  return `?${p.toString()}`;
}
export interface AnalyticsWindow { from: string; to: string; bucket: 'day' | 'week' }
export interface AnalyticsEnvelope<T> {
  current: T;
  previous: T | null;
  money_visible: boolean;
  window: AnalyticsWindow;
  request_id: string;
}
export interface OverviewKpis {
  bookings: number; items: number;
  captured: number | null; refunded: number | null;
  refunds_pending_count: number; refunds_pending: number | null;
  net: number | null; company_revenue: number | null; aov: number | null;
  cancellation_rate: number | null; utilization_pct: number | null;
}
export interface RevenuePoint {
  bucket: string; captured: number | null; refunded: number | null; net: number | null;
  rent: number | null; deposit: number | null; company_revenue: number | null; payouts: number | null;
}
export interface RevenueReport { totals: RevenuePoint; series: RevenuePoint[] }
export interface BookingPoint { bucket: string; bookings: number; items: number; cancellations: number }
export interface KeyCount { key: string; count: number }
export interface BookingsReport {
  totals: BookingPoint; series: BookingPoint[];
  by_state: KeyCount[]; by_category: KeyCount[];
  avg_lead_days: number | null; avg_rental_days: number | null;
}
export interface SlotCapacity { kind: string; capacity: number; confirmed: number; pct: number | null }
export interface ListingRow { listing_id: string; category: string | null; items: number | null; rent: number | null; created_at: string | null }
export interface InventoryReport {
  utilization_pct: number | null; readiness_mix: KeyCount[]; custody_mix: KeyCount[];
  slot_capacity: SlotCapacity[]; top_listings: ListingRow[]; idle_listings: ListingRow[];
}
export interface FunnelStage { key: string; label: string; count: number; distinct_users: number }
export interface FunnelReport { stages: FunnelStage[]; hold_expiry_rate: number | null; tryon_sessions: number }
export interface PartnerRow {
  partner_id: string; display_name: string; kind: string;
  active_listings: number; items_booked: number;
  rent_gmv: number | null; owner_share: number | null;
  payouts_completed: number | null; open_payable: number | null;
}
export const getAnalyticsOverview = (b: string, t: string, q: AnalyticsQuery) =>
  req<AnalyticsEnvelope<OverviewKpis>>(b, 'GET', `/api/v1/admin/analytics/overview${analyticsQs(q)}`, t);
export const getAnalyticsRevenue = (b: string, t: string, q: AnalyticsQuery) =>
  req<AnalyticsEnvelope<RevenueReport>>(b, 'GET', `/api/v1/admin/analytics/revenue${analyticsQs(q)}`, t);
export const getAnalyticsBookings = (b: string, t: string, q: AnalyticsQuery) =>
  req<AnalyticsEnvelope<BookingsReport>>(b, 'GET', `/api/v1/admin/analytics/bookings${analyticsQs(q)}`, t);
export const getAnalyticsInventory = (b: string, t: string, q: AnalyticsQuery) =>
  req<AnalyticsEnvelope<InventoryReport>>(b, 'GET', `/api/v1/admin/analytics/inventory${analyticsQs(q)}`, t);
export const getAnalyticsFunnel = (b: string, t: string, q: AnalyticsQuery) =>
  req<AnalyticsEnvelope<FunnelReport>>(b, 'GET', `/api/v1/admin/analytics/funnel${analyticsQs(q)}`, t);
export const getAnalyticsPartners = (b: string, t: string, q: AnalyticsQuery) =>
  req<AnalyticsEnvelope<PartnerRow[]>>(b, 'GET', `/api/v1/admin/analytics/partners${analyticsQs(q)}`, t);

// Integrations & providers (admin). Secret values are write-only: the API
// returns masked hints only, and PUT semantics are keep/replace/remove.
export type IntegrationView = components['schemas']['IntegrationView'];
export type IntegrationRuntime = components['schemas']['RuntimeView'];
export type IntegrationSecret = components['schemas']['SecretView'];
export type IntegrationProvider = components['schemas']['ProviderSpec'];
export type IntegrationField = components['schemas']['FieldSpec'];
export type IntegrationTestResult = components['schemas']['TestResult'];
export interface IntegrationCatalogEntry { category: components['schemas']['Category']; providers: IntegrationProvider[] }
export interface IntegrationsResponse { integrations: IntegrationView[]; catalog: IntegrationCatalogEntry[]; request_id: string }
export interface IntegrationResponse { integration: IntegrationView; request_id: string }
export interface IntegrationTestResponse { integration: IntegrationView; test: IntegrationTestResult; request_id: string }
export interface IntegrationUpsertBody {
  provider: string;
  environment: string;
  settings?: Record<string, string>;
  secrets?: Record<string, string | null>;
  expected_revision?: number | null;
}
export const listIntegrations = (b: string, t: string) =>
  req<IntegrationsResponse>(b, 'GET', '/api/v1/admin/integrations', t);
export const getIntegration = (b: string, t: string, category: string) =>
  req<IntegrationResponse>(b, 'GET', `/api/v1/admin/integrations/${category}`, t);
export const upsertIntegration = (b: string, t: string, category: string, body: IntegrationUpsertBody) =>
  req<IntegrationResponse>(b, 'PUT', `/api/v1/admin/integrations/${category}`, t, body);
export const deleteIntegration = (b: string, t: string, category: string) =>
  req<IntegrationResponse>(b, 'DELETE', `/api/v1/admin/integrations/${category}`, t);
export const testIntegration = (b: string, t: string, category: string) =>
  req<IntegrationTestResponse>(b, 'POST', `/api/v1/admin/integrations/${category}/test`, t, {});
export const setIntegrationEnabled = (b: string, t: string, category: string, enabled: boolean, confirmLive = false) =>
  req<IntegrationResponse>(b, 'POST', `/api/v1/admin/integrations/${category}/enablement`, t, { enabled, confirm_live: confirmLive });
export const analyticsTestEvent = (b: string, t: string) =>
  req<{ queued: boolean; note?: string }>(b, 'POST', '/api/v1/admin/integrations/analytics/test-event', t, {});

/** WAHA session (admin). QR is fetched separately as binary PNG via {@link fetchWahaQrPng}. */
export interface WahaStatus { session: string; status: string; request_id: string }
export const getWahaStatus = (b: string, t: string) =>
  req<WahaStatus>(b, 'GET', '/api/v1/admin/waha/status', t);
export const startWahaSession = (b: string, t: string) =>
  req<WahaStatus>(b, 'POST', '/api/v1/admin/waha/start', t, {});

/** Pairing QR (PNG). Uses BFF cookie auth; never JSON-parses success responses. */
export async function fetchWahaQrPng(b: string, signal?: AbortSignal): Promise<Blob> {
  const response = await fetch(`${b.replace(/\/$/, '')}/api/v1/admin/waha/qr`, {
    method: 'GET',
    signal,
    cache: 'no-store',
    credentials: 'same-origin',
  });
  const contentType = response.headers.get('content-type') ?? '';
  if (response.status === 409) {
    const value: unknown = await response.json().catch(() => ({}));
    const code =
      value && typeof value === 'object' && 'code' in value ? String((value as { code: unknown }).code) : 'WAHA_QR_NOT_AVAILABLE';
    throw new Error(code);
  }
  if (!response.ok) {
    const value: unknown = await response.json().catch(() => ({}));
    const code =
      value && typeof value === 'object' && 'code' in value ? String((value as { code: unknown }).code) : 'REQUEST_FAILED';
    throw new Error(code);
  }
  if (!contentType.includes('image/png')) throw new Error('INVALID_RESPONSE');
  return response.blob();
}
