// Privacy allowlist — fields that must NEVER reach analytics payloads.
const PROHIBITED = new Set([
  'phone', 'mobile', 'email', 'otp', 'otp_code', 'token', 'password', 'pin',
  'password_hash', 'pin_hash', 'refresh_hash', 'signature', 'signed_url',
  'id_number', 'aadhaar', 'pan', 'document', 'kyc', 'identity', 'selfie',
  'photo_url', 'image_url', 'photo', 'bank', 'account_number', 'ifsc',
  'card', 'cvv', 'address_line', 'body', 'payload', 'request', 'response',
]);

/// Returns a copy of `props` with prohibited keys removed — analytics must
/// never carry identity, credentials, media or raw payloads.
export function scrubProperties(
  props: Record<string, string | number | boolean>,
): Record<string, string | number | boolean> {
  const out: Record<string, string | number | boolean> = {};
  for (const [k, v] of Object.entries(props)) {
    const key = k.toLowerCase();
    if (!PROHIBITED.has(key) && !PROHIBITED.has(key.replace(/[^a-z0-9]/g, '_'))) {
      out[k] = v;
    }
  }
  return out;
}

/// actor_id must be an internal UUID — never a phone/email/OTP.
export function isAllowedActorId(id: string): boolean {
  return /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i.test(id);
}
