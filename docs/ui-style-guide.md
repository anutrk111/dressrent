# UI style guide (Rev-3)

Benchmarks: Linear / Stripe Dashboard. Rules for every new screen:

- **Structure**: `PageHeader` (title+description+actions) → `FilterBar`/content → `DataTable` or `Card` grid. Row → detail opens `Sheet` (right drawer), never a modal for browsing.
- **States are mandatory**: loading = `Skeleton`/`TableSkeleton` (never a bare "Loading…" text); empty = `EmptyState` with CTA; error = inline `role="alert"` + `request_id` when available; denied = dedicated 403 view.
- **Feedback**: every mutation → `ConfirmDialog` with business context (amounts, refs, consequences) → `toast` result. Finance mutations: pending → server state only; no optimistic success.
- **Domain states**: use `StatusBadge` (state string → variant); never invent color per screen.
- **Formatting**: `MoneyText` (paise→₹ en-IN), `DateTimeText` (en-IN), `IdChip` (mono+copy) — never ad-hoc `toLocaleString` in screens.
- **Forms**: `FormField` (label+hint+error); field errors from `ApiError.fields`.
- **Density**: tables default comfortable; compact via prop where offered. Touch targets ≥ 36px web / 44px mobile.
- **Icons**: lucide only. **No emojis in UI.**
- **Privacy**: no OTP/identity values/phone numbers/signed URLs in toasts, logs, analytics or screenshots; IDENTITY-class media only via the authenticated viewer (contract C3), never list thumbnails.
- **Keyboard**: all flows keyboard-completable; `⌘K` palette for nav/actions in admin.
