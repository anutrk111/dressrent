export const RUNS = [
  { slot: '9–11 am', run: 'Drop', id: 'OX-1107-0142', outfit: 'Red bridal lehenga', area: 'Vyapar Vihar', rider: 'Ravi', status: 'Delivered', tone: 'green' as const },
  { slot: '9–11 am', run: 'Pickup', id: 'OX-1101-0119', outfit: 'Navy tuxedo set', area: 'Sarkanda', rider: 'Aman', status: 'Collected', tone: 'green' as const },
  { slot: '12–2 pm', run: 'Drop', id: 'OX-1107-0145', outfit: 'Ivory sherwani + safa', area: 'Torwa', rider: 'Ravi', status: 'Out for delivery', tone: 'pink' as const },
  { slot: '12–2 pm', run: 'Drop', id: 'OX-1108-0147', outfit: 'Banarasi silk saree', area: 'Nehru Nagar', rider: 'Sunil', status: 'Packing', tone: 'gold' as const },
  { slot: '4–6 pm', run: 'Pickup', id: 'OX-1104-0131', outfit: 'Pastel anarkali', area: 'Mangla', rider: 'Aman', status: 'Scheduled', tone: 'plain' as const },
  { slot: 'Overdue', run: 'Pickup', id: 'OX-1030-0128', outfit: 'Gold kundan necklace set', area: 'Seepat Road', rider: 'Sunil', status: 'Late · 1 day', tone: 'pink' as const },
];

export const RENTING = [
  { label: 'Lehenga', count: 18 },
  { label: 'Saree', count: 8 },
  { label: 'Fusion wear', count: 6 },
  { label: 'Sherwani', count: 11 },
  { label: 'Bandhgala', count: 7 },
];

export const BUSY = [
  { day: 'Thu', date: '12 Nov', count: '5 outfits' },
  { day: 'Sun', date: '22 Nov', count: '9 outfits' },
  { day: 'Thu', date: '26 Nov', count: '8 outfits' },
  { day: 'Fri', date: '4 Dec', count: '6 outfits' },
];

export type BookingFilter = 'All' | 'Women' | 'Men' | 'Lehenga' | 'Saree' | 'Fusion wear' | 'Sherwani' | 'Bandhgala' | 'Occasion';

export type BookingCard = {
  id: string;
  title: string;
  when: string;
  start: string;
  end: string;
  note: string;
  tone: 'paid' | 'due' | 'packing' | 'qc';
  group: 'Token paid' | 'Balance due' | 'Ready to dispatch';
  categories: BookingFilter[];
};

export const BOOKINGS: BookingCard[] = [
  { id: 'OX-1121-0156', title: 'Rani pink bridal lehenga', when: '21–23 Nov · Rent ₹4,500', start: '2026-11-21', end: '2026-11-23', note: 'Token ₹675 paid', tone: 'paid', group: 'Token paid', categories: ['Women', 'Lehenga', 'Occasion'] },
  { id: 'OX-1125-0158', title: 'Maroon velvet sherwani', when: '25–27 Nov · Rent ₹2,800', start: '2026-11-25', end: '2026-11-27', note: 'Token ₹420 paid', tone: 'paid', group: 'Token paid', categories: ['Men', 'Sherwani'] },
  { id: 'OX-1203-0160', title: 'Black tuxedo', when: '3–5 Dec · Rent ₹1,200', start: '2026-12-03', end: '2026-12-05', note: 'Token ₹299 paid (minimum)', tone: 'paid', group: 'Token paid', categories: ['Men'] },
  { id: 'OX-1118-0151', title: 'Peach organza lehenga', when: '16–18 Nov · Rent ₹5,600', start: '2026-11-16', end: '2026-11-18', note: '₹6,660 due 9 Nov', tone: 'due', group: 'Balance due', categories: ['Women', 'Lehenga'] },
  { id: 'OX-1118-0152', title: 'Bandhgala Jodhpuri suit', when: '16–17 Nov · Rent ₹1,800', start: '2026-11-16', end: '2026-11-17', note: '₹3,401 due 9 Nov · Incl. ₹100 delivery', tone: 'due', group: 'Balance due', categories: ['Men', 'Bandhgala'] },
  { id: 'OX-1108-0147', title: 'Banarasi silk saree', when: 'Drop today 12–2 pm · Nehru Nagar', start: '2026-11-07', end: '2026-11-07', note: 'Packing', tone: 'packing', group: 'Ready to dispatch', categories: ['Women', 'Saree'] },
  { id: 'OX-1111-0149', title: 'Kundan jhumka set', when: 'Drop 11 Nov · Sarkanda', start: '2026-11-11', end: '2026-11-11', note: 'QC passed', tone: 'qc', group: 'Ready to dispatch', categories: [] },
];

export const LISTINGS = [
  { seller: 'Women · Lehenga · Kavita Verma (S-118) · +91 98270 00118', name: 'Emerald green lehenga', rent: '₹3,200 / 3 days', sale: '₹18,000', size: 'S · waist 28', alterations: 'Allowed', photos: '4 photos', ask: '' },
  { seller: 'Men · Sherwani · Rahul Tiwari (S-121) · +91 98270 002121', name: 'Cream Indo-western sherwani', rent: '₹2,500 / 3 days', sale: 'Rent only', size: '40 · chest', alterations: 'Not allowed', photos: '5 photos', ask: '' },
  { seller: 'Women · Fusion wear · Neha Agrawal (S-104) · +91 98270 00104', name: 'Ivory fusion gown', rent: '₹3,600 / 3 days', sale: 'Rent only', size: 'M', alterations: 'Not applicable', photos: '4 photos', ask: '' },
];

export const PAYOUTS = [
  { seller: 'Neha Agrawal', code: 'S-104 · +91 98270 00104', live: '7', rentals: '6', earned: '₹17,400', token: '₹210', payout: '₹5,430', status: 'Ready · 10 Nov', tone: 'green' as const },
  { seller: 'Priya Sahu', code: 'S-109 · +91 98270 00109', live: '4', rentals: '3', earned: '₹6,300', token: '—', payout: '₹1,890', status: 'Ready · 10 Nov', tone: 'green' as const },
  { seller: 'Ritu Gupta', code: 'S-112 · +91 98270 00112', live: '9', rentals: '5', earned: '₹14,200', token: '₹150', payout: '₹4,410', status: 'On hold · QC claim', tone: 'pink' as const },
  { seller: 'Rahul Tiwari', code: 'S-121 · +91 98270 002121', live: '5', rentals: '4', earned: '₹9,800', token: '—', payout: '₹2,940', status: 'Paid 1 Nov', tone: 'plain' as const },
  { seller: 'Kavita Verma', code: 'S-118 · +91 98270 00118', live: '0', rentals: '0', earned: '₹0', token: '—', payout: '₹0', status: 'New · first listing in review', tone: 'gold' as const },
];

export const RIDERS = [
  {
    name: 'Ravi', initial: 'R', meta: 'Scooter · North zone · 3 stops',
    stops: [
      { time: '9–11 am · Drop', state: 'Delivered 9:40', tone: 'plain' as const, id: 'OX-1107-0142 · Red bridal lehenga', note: 'Vyapar Vihar · OTP verified · photo saved' },
      { time: '12–2 pm · Drop', state: 'On the way · 8 min', tone: 'pink' as const, id: 'OX-1107-0145 · Ivory sherwani + safa', note: 'Torwa · fitting trial at door' },
      { time: '4–6 pm · Drop', state: 'Scheduled', tone: 'plain' as const, id: 'OX-1108-0148 · Pink anarkali', note: 'Uslapur' },
    ],
  },
  {
    name: 'Aman', initial: 'A', meta: 'Scooter · East zone · 4 stops',
    stops: [
      { time: '9–11 am · Pickup', state: 'Collected 10:15', tone: 'plain' as const, id: 'OX-1101-0119 · Navy tuxedo set', note: 'Sarkanda · sent to QC' },
      { time: '12–2 pm · Drop', state: 'Next stop', tone: 'plain' as const, id: 'OX-1108-0146 · Green bandhgala', note: 'Link Road' },
      { time: '4–6 pm · Pickup', state: 'Scheduled', tone: 'plain' as const, id: 'OX-1104-0131 · Pastel anarkali', note: 'Mangla' },
      { time: '6–8 pm · Drop', state: 'Scheduled', tone: 'plain' as const, id: 'OX-1109-0150 · Wine silk saree', note: 'Sarkanda' },
    ],
  },
  {
    name: 'Sunil', initial: 'S', meta: 'Bike · South zone · 3 stops',
    stops: [
      { time: 'First stop · Pickup', state: 'Late · 1 day', tone: 'pink' as const, id: 'OX-1030-0128 · Gold kundan necklace set', note: 'Seepat Road · customer asked for 11 am' },
      { time: '12–2 pm · Drop', state: 'Packing', tone: 'gold' as const, id: 'OX-1108-0147 · Banarasi silk saree', note: 'Nehru Nagar' },
      { time: '6–8 pm · Pickup', state: 'Scheduled', tone: 'plain' as const, id: 'OX-1105-0135 · Maroon dupatta set', note: 'Telipara' },
    ],
  },
];

export const SLOTS = [
  { slot: '9–11 am', sat: '2 / 6', sun: '4 / 6', mon: '1 / 6', tue: '0 / 6' },
  { slot: '12–2 pm', sat: '3 / 6', sun: '6 / 6 full', mon: '2 / 6', tue: '1 / 6' },
  { slot: '4–6 pm', sat: '2 / 6', sun: '5 / 6', mon: '3 / 6', tue: '2 / 6' },
  { slot: '6–8 pm', sat: '2 / 6', sun: '3 / 6', mon: '1 / 6', tue: '0 / 6' },
];

export const CUSTOMERS = [
  { code: 'C-1984', phone: '+91 94•••• ••102', area: 'Sarkanda', bookings: '5', latest: 'Navy tuxedo set', deposit: '₹2,200', tag: 'Regular · refund after QC', tone: 'green' as const },
  { code: 'C-2087', phone: '+91 98•••• ••410', area: 'Vyapar Vihar', bookings: '3', latest: 'Rani pink bridal lehenga', deposit: '—', tag: 'Balance due 14 Nov', tone: 'gold' as const },
  { code: 'C-2141', phone: '+91 70•••• ••856', area: 'Seepat Road', bookings: '1', latest: 'Gold kundan necklace set', deposit: '₹1,100', tag: 'Late return', tone: 'pink' as const },
  { code: 'C-2203', phone: '+91 88•••• ••327', area: 'Torwa', bookings: '1', latest: 'Ivory sherwani + safa', deposit: '₹3,000', tag: 'New', tone: 'plain' as const },
  { code: 'C-2219', phone: '+91 79•••• ••654', area: 'Nehru Nagar', bookings: '1', latest: 'Banarasi silk saree', deposit: '₹1,500', tag: 'New', tone: 'plain' as const },
];

export const SELLERS = [
  { name: 'Neha Agrawal', code: 'S-104', phone: '+91 98270 00104', address: 'House 21, Shubham Vihar, Bilaspur', joined: 'Sep 2026', listings: '7' },
  { name: 'Priya Sahu', code: 'S-109', phone: '+91 98270 00109', address: 'B-7, Kranti Nagar, Bilaspur', joined: 'Sep 2026', listings: '4' },
  { name: 'Ritu Gupta', code: 'S-112', phone: '+91 98270 00112', address: '14 Vinoba Nagar, Bilaspur', joined: 'Oct 2026', listings: '9' },
  { name: 'Rahul Tiwari', code: 'S-121', phone: '+91 98270 002121', address: 'Plot 3, Rajkishore Nagar, Bilaspur', joined: 'Oct 2026', listings: '5' },
  { name: 'Kavita Verma', code: 'S-118', phone: '+91 98270 00118', address: '22 Jarhabhata, Bilaspur', joined: 'Nov 2026', listings: '0 live · 1 in rev' },
];

export const REVIEWS = [
  { code: 'C-1984 · Navy tuxedo set', stars: '★★★★★', text: '“Fitting ekdum perfect thi aur delivery time pe aa gayi. Agli shaadi ke liye phir yahin se lunga.”', action: 'Publish' },
  { code: 'C-2190 · Mustard anarkali', stars: '★★★★☆', text: '“Anarkali sundar thi, par dupatte pe halka sa daag tha.”', extra: 'Linked to QC claim on OX-1103-0125', action: 'Publish with reply' },
];

export const AREAS = ['Vyapar Vihar', 'Sarkanda', 'Torwa', 'Mangla', 'Nehru Nagar', 'Seepat Road', 'Link Road', 'Uslapur', 'Telipara'];

export const WHATSAPP = [
  'Booking confirmed (token received)',
  'Balance reminders · 3 days before and on due date',
  'Out for delivery, with OTP',
  'Return pickup reminder · day before',
  'Deposit refunded',
  'Seller: new booking and payout sent',
];
