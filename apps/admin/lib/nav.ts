import {
  Activity, Banknote, BookOpenCheck, Boxes, CalendarClock, CalendarRange, ChartLine,
  CircleDollarSign, ClipboardCheck, Filter, FileText, Handshake, Landmark, LayoutDashboard,
  MessageSquare, PackageSearch, Plug, Receipt, ShieldCheck, Sparkles, Truck, Undo2,
  UserCheck, Users, Wrench,
} from 'lucide-react';
import type { LucideIcon } from 'lucide-react';

export interface NavItem { label: string; href: string; icon: LucideIcon; scope?: string }
export interface NavGroup { label: string; items: NavItem[] }

/** 15 docs/06 modules → 8 nav groups; `scope` = permission needed to see item. */
export const NAV: NavGroup[] = [
  { label: 'Overview', items: [
    { label: 'Dashboard', href: '/', icon: LayoutDashboard },
    { label: 'Ops reviews', href: '/ops/reviews', icon: Activity, scope: 'ops.assign' },
  ]},
  { label: 'Analytics', items: [
    { label: 'Overview', href: '/analytics', icon: ChartLine, scope: 'analytics.view' },
    { label: 'Revenue', href: '/analytics/revenue', icon: CircleDollarSign, scope: 'finance.manage' },
    { label: 'Bookings', href: '/analytics/bookings', icon: CalendarRange, scope: 'analytics.view' },
    { label: 'Inventory', href: '/analytics/inventory', icon: Boxes, scope: 'analytics.view' },
    { label: 'Funnel', href: '/analytics/funnel', icon: Filter, scope: 'analytics.view' },
    { label: 'Partners', href: '/analytics/partners', icon: Handshake, scope: 'analytics.view' },
  ]},
  { label: 'Operations', items: [
    { label: 'Dispatch', href: '/ops/dispatch', icon: Truck, scope: 'ops.assign' },
    { label: 'Custody', href: '/ops/custody', icon: PackageSearch, scope: 'order.view' },
    { label: 'Inspections', href: '/assessment', icon: ClipboardCheck, scope: 'inspection.review' },
  ]},
  { label: 'Approvals', items: [
    { label: 'Compliance', href: '/compliance', icon: UserCheck, scope: 'compliance.review' },
    { label: 'Identity reviews', href: '/identity', icon: ShieldCheck, scope: 'identity.review' },
    { label: 'Valuation desk', href: '/valuation', icon: FileText, scope: 'valuation.review' },
  ]},
  { label: 'Catalog', items: [
    { label: 'Listings & units', href: '/catalog', icon: BookOpenCheck, scope: 'publication.approve' },
    { label: 'Calendar', href: '/calendar', icon: CalendarClock, scope: 'calendar.manage' },
  ]},
  { label: 'Finance', items: [
    { label: 'Orders', href: '/finance/orders', icon: Receipt, scope: 'order.view' },
    { label: 'Refunds', href: '/finance/refunds', icon: Undo2, scope: 'refund.execute' },
    { label: 'Reconciliation', href: '/finance/reconciliation', icon: Landmark, scope: 'refund.execute' },
    { label: 'Payouts', href: '/finance/payouts', icon: Banknote, scope: 'payout.execute' },
    { label: 'Settlements', href: '/finance/settlements', icon: FileText, scope: 'refund.execute' },
  ]},
  { label: 'Engagement', items: [
    { label: 'Messaging', href: '/messaging', icon: MessageSquare, scope: 'ops.assign' },
    { label: 'Try-on', href: '/tryon', icon: Sparkles },
    { label: 'Content', href: '/content', icon: Wrench },
  ]},
  { label: 'Settings', items: [
    { label: 'Policy & agreements', href: '/settings/policy', icon: FileText, scope: 'policy.manage' },
    { label: 'Integrations', href: '/integrations', icon: Plug, scope: 'integrations.manage' },
    { label: 'Users & audit', href: '/settings/security', icon: Users },
  ]},
];
