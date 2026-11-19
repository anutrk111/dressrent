import { CalendarDays, LayoutGrid, Settings, Shirt, Tag, Truck, Users } from 'lucide-react';
import type { LucideIcon } from 'lucide-react';

export interface NavItem {
  label: string;
  href: string;
  icon: LucideIcon;
  badge?: string;
}

export const NAV: NavItem[] = [
  { label: 'Overview', href: '/', icon: LayoutGrid },
  { label: 'Products', href: '/products', icon: Shirt },
  { label: 'Bookings', href: '/bookings', icon: CalendarDays },
  { label: 'Listings & payouts', href: '/listings', icon: Tag, badge: '3' },
  { label: 'Deliveries', href: '/deliveries', icon: Truck },
  { label: 'Customers & sellers', href: '/customers', icon: Users },
  { label: 'Settings', href: '/settings', icon: Settings },
];
