import {
  Activity, Banknote, BookOpenCheck, Boxes, CalendarClock, CalendarRange, ChartLine,
  CircleDollarSign, ClipboardCheck, Filter, FileText, Handshake, Landmark, LayoutDashboard,
  MessageSquare, PackageSearch, Plug, Receipt, ShieldCheck, Sparkles, Truck, Undo2,
  UserCheck, Users, Wrench,
} from 'lucide-react';
import type { LucideIcon } from 'lucide-react';

export interface NavItem { label: string; href: string; icon: LucideIcon; scope?: string }
export interface NavGroup { label: string; sub?: string; items: NavItem[] }

/** PDF "OutfiX Control Panel" six areas; existing routes preserved —
 *  items are regrouped under the PDF's nav labels, permission `scope`
 *  unchanged. `scope` = permission needed to see item. */
export const NAV: NavGroup[] = [
  { label: 'Overview', items: [
    { label: 'Dashboard', href: '/', icon: LayoutDashboard },
    { label: 'Ops reviews', href: '/ops/reviews', icon: Activity, scope: 'ops.assign' },
  ]},
  { label: 'Bookings', items: [
    { label: 'Rental bookings', href: '/finance/orders', icon: Receipt, scope: 'order.view' },
    { label: 'Booking calendar', href: '/calendar', icon: CalendarClock, scope: 'calendar.manage' },
    { label: 'Bookings analytics', href: '/analytics/bookings', icon: CalendarRange, scope: 'analytics.view' },
  ]},
  { label: 'Listings & payouts', items: [
    { label: 'Listings & units', href: '/catalog', icon: BookOpenCheck, scope: 'publication.approve' },
    { label: 'Valuation desk', href: '/valuation', icon: FileText, scope: 'valuation.review' },
    { label: 'Payouts', href: '/finance/payouts', icon: Banknote, scope: 'payout.execute' },
    { label: 'Settlements', href: '/finance/settlements', icon: FileText, scope: 'refund.execute' },
    { label: 'Refunds', href: '/finance/refunds', icon: Undo2, scope: 'refund.execute' },
    { label: 'Reconciliation', href: '/finance/reconciliation', icon: Landmark, scope: 'refund.execute' },
  ]},
  { label: 'Deliveries', items: [
    { label: 'Dispatch', href: '/ops/dispatch', icon: Truck, scope: 'ops.assign' },
    { label: 'Worker controls', href: '/workers', icon: Wrench, scope: 'worker.view' },
    { label: 'Inspections', href: '/assessment', icon: ClipboardCheck, scope: 'inspection.review' },
    { label: 'Custody', href: '/ops/custody', icon: PackageSearch, scope: 'order.view' },
  ]},
  { label: 'Customers & sellers', items: [
    { label: 'Identity reviews', href: '/identity', icon: ShieldCheck, scope: 'identity.review' },
    { label: 'Compliance', href: '/compliance', icon: UserCheck, scope: 'compliance.review' },
    { label: 'Partner analytics', href: '/analytics/partners', icon: Handshake, scope: 'analytics.view' },
  ]},
  { label: 'Settings', items: [
    { label: 'Booking rules', href: '/settings/policy', icon: FileText, scope: 'policy.manage' },
    { label: 'Payment report', href: '/finance/payment-report', icon: Receipt, scope: 'finance.manage' },
    { label: 'Message templates', href: '/messaging', icon: MessageSquare, scope: 'ops.assign' },
    { label: 'Content & landing', href: '/content', icon: Wrench },
    { label: 'Integrations', href: '/integrations', icon: Plug, scope: 'integrations.manage' },
    { label: 'Team & audit', href: '/settings/security', icon: Users },
  ]},
  { label: 'Analytics', sub: 'supplementary', items: [
    { label: 'Overview', href: '/analytics', icon: ChartLine, scope: 'analytics.view' },
    { label: 'Revenue', href: '/analytics/revenue', icon: CircleDollarSign, scope: 'finance.manage' },
    { label: 'Inventory', href: '/analytics/inventory', icon: Boxes, scope: 'analytics.view' },
    { label: 'Funnel', href: '/analytics/funnel', icon: Filter, scope: 'analytics.view' },
  ]},
  { label: 'Engagement', sub: 'supplementary', items: [
    { label: 'Try-on', href: '/tryon', icon: Sparkles },
  ]},
];
