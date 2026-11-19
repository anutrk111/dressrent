export type Look = {
  id: string;
  name: string;
  category: string;
  group: string;
  colour: string;
  fabric: string;
  description: string;
  rentPaise: number;
  depositPaise: number;
  image: string;
  audience: 'women' | 'men';
  occasions: string[];
  fresh: boolean;
};

export const LOOKS: Look[] = [
  {
    id: 'ivory',
    name: 'Ivory zari lehenga',
    category: 'Couture',
    group: 'Lehenga',
    colour: 'Ivory',
    fabric: 'Silk with gold zari',
    description: 'Ivory silk lehenga with gold zari, paired with a blouse and dupatta. Reserved by the night and returned in the same condition.',
    rentPaise: 480000,
    depositPaise: 2000000,
    image: '/landing/look-ivory-lehenga.jpg',
    audience: 'women',
    occasions: ['Bridal', 'Reception'],
    fresh: true,
  },
  {
    id: 'blush',
    name: 'Blush threadwork lehenga',
    category: 'Couture',
    group: 'Lehenga',
    colour: 'Blush',
    fabric: 'Net with silver thread',
    description: 'Blush lehenga with silver threadwork, cut for sangeet and reception nights.',
    rentPaise: 520000,
    depositPaise: 2000000,
    image: '/landing/look-blush-lehenga.jpg',
    audience: 'women',
    occasions: ['Sangeet', 'Reception'],
    fresh: true,
  },
  {
    id: 'champagne',
    name: 'Champagne sequin lehenga',
    category: 'Couture',
    group: 'Lehenga',
    colour: 'Champagne',
    fabric: 'Sequin silk',
    description: 'Champagne sequin lehenga with a fitted blouse and a light dupatta.',
    rentPaise: 560000,
    depositPaise: 2500000,
    image: '/landing/look-champagne-lehenga.jpg',
    audience: 'women',
    occasions: ['Sangeet', 'Festive'],
    fresh: false,
  },
  {
    id: 'rose',
    name: 'Rose gold lehenga',
    category: 'Couture',
    group: 'Lehenga',
    colour: 'Rose gold',
    fabric: 'Embroidered net',
    description: 'Rose gold embroidered lehenga, held as a single verified unit.',
    rentPaise: 450000,
    depositPaise: 1800000,
    image: '/landing/look-rose-lehenga.jpg',
    audience: 'women',
    occasions: ['Cocktail', 'Evening'],
    fresh: false,
  },
  {
    id: 'maroon',
    name: 'Maroon festive lehenga',
    category: 'Couture',
    group: 'Lehenga',
    colour: 'Maroon',
    fabric: 'Silk with gold embroidery',
    description: 'Maroon festive lehenga with dense gold embroidery and a matching dupatta.',
    rentPaise: 620000,
    depositPaise: 2500000,
    image: '/landing/cat-lehenga.jpg',
    audience: 'women',
    occasions: ['Festive', 'Bridal', 'Haldi'],
    fresh: true,
  },
  {
    id: 'saree',
    name: 'Champagne silk saree',
    category: 'Couture',
    group: 'Saree',
    colour: 'Champagne',
    fabric: 'Silk',
    description: 'Champagne silk saree with a fine gold border, draped for evening wear.',
    rentPaise: 280000,
    depositPaise: 1000000,
    image: '/landing/cat-saree.jpg',
    audience: 'women',
    occasions: ['Reception', 'Festive'],
    fresh: false,
  },
  {
    id: 'fusion',
    name: 'Ivory fusion gown',
    category: 'Couture',
    group: 'Fusion',
    colour: 'Ivory',
    fabric: 'Silk drape',
    description: 'Ivory fusion gown with a soft drape, for cocktail and reception.',
    rentPaise: 360000,
    depositPaise: 1200000,
    image: '/landing/cat-fusion.jpg',
    audience: 'women',
    occasions: ['Cocktail', 'Evening'],
    fresh: true,
  },
  {
    id: 'sherwani',
    name: 'Ivory sherwani set',
    category: 'Couture',
    group: 'Sherwani',
    colour: 'Ivory',
    fabric: 'Silk',
    description: 'Ivory sherwani set for groom and guest nights, with a narrow collar.',
    rentPaise: 420000,
    depositPaise: 1500000,
    image: '/landing/hero-sherwani.jpg',
    audience: 'men',
    occasions: ['Groom', 'Sangeet', 'Reception'],
    fresh: true,
  },
  {
    id: 'bandhgala',
    name: 'Black bandhgala set',
    category: 'Couture',
    group: 'Bandhgala',
    colour: 'Black',
    fabric: 'Textured wool',
    description: 'Black bandhgala set for evening and reception, cut close through the shoulder.',
    rentPaise: 380000,
    depositPaise: 1400000,
    image: '/landing/menu-bandhgala.jpg',
    audience: 'men',
    occasions: ['Reception', 'Evening', 'Cocktail'],
    fresh: false,
  },
  {
    id: 'guest',
    name: 'Black guest sherwani',
    category: 'Couture',
    group: 'Sherwani',
    colour: 'Black',
    fabric: 'Silk',
    description: 'Black sherwani for the groom’s guests, with a straight hem and a narrow stole.',
    rentPaise: 390000,
    depositPaise: 1400000,
    image: '/landing/cat-sherwani.jpg',
    audience: 'men',
    occasions: ['Sangeet', 'Reception', 'Festive'],
    fresh: true,
  },
  {
    id: 'saree-ivory',
    name: 'Ivory border saree',
    category: 'Couture',
    group: 'Saree',
    colour: 'Ivory',
    fabric: 'Silk with a gold border',
    description: 'Ivory silk saree with a fine gold border, draped for reception.',
    rentPaise: 320000,
    depositPaise: 1200000,
    image: '/landing/look-saree-ivory.jpg',
    audience: 'women',
    occasions: ['Reception'],
    fresh: true,
  },
  {
    id: 'saree-maroon',
    name: 'Maroon zari saree',
    category: 'Couture',
    group: 'Saree',
    colour: 'Maroon',
    fabric: 'Silk with gold zari',
    description: 'Maroon silk saree with a dense gold border, held for festive nights.',
    rentPaise: 340000,
    depositPaise: 1200000,
    image: '/landing/look-saree-maroon.jpg',
    audience: 'women',
    occasions: ['Festive', 'Bridal'],
    fresh: true,
  },
  {
    id: 'saree-black',
    name: 'Black evening saree',
    category: 'Couture',
    group: 'Saree',
    colour: 'Black',
    fabric: 'Silk',
    description: 'Black silk saree with a narrow gold border, for evening and cocktail.',
    rentPaise: 300000,
    depositPaise: 1000000,
    image: '/landing/look-saree-black.jpg',
    audience: 'women',
    occasions: ['Evening', 'Cocktail'],
    fresh: false,
  },
  {
    id: 'fusion-blush',
    name: 'Blush drape gown',
    category: 'Couture',
    group: 'Fusion',
    colour: 'Blush',
    fabric: 'Silk drape',
    description: 'Blush fusion gown with a soft drape and a light dupatta.',
    rentPaise: 380000,
    depositPaise: 1400000,
    image: '/landing/look-fusion-blush.jpg',
    audience: 'women',
    occasions: ['Cocktail'],
    fresh: true,
  },
  {
    id: 'fusion-black',
    name: 'Black column gown',
    category: 'Couture',
    group: 'Fusion',
    colour: 'Black',
    fabric: 'Silk',
    description: 'Black column fusion gown with a sheer dupatta, cut for evening.',
    rentPaise: 400000,
    depositPaise: 1400000,
    image: '/landing/look-fusion-black.jpg',
    audience: 'women',
    occasions: ['Evening'],
    fresh: false,
  },
  {
    id: 'fusion-gold',
    name: 'Champagne drape set',
    category: 'Couture',
    group: 'Fusion',
    colour: 'Champagne',
    fabric: 'Silk drape',
    description: 'Champagne fusion set with a fitted blouse and a flowing skirt.',
    rentPaise: 410000,
    depositPaise: 1500000,
    image: '/landing/look-fusion-gold.jpg',
    audience: 'women',
    occasions: ['Reception', 'Festive'],
    fresh: true,
  },
  {
    id: 'sherwani-maroon',
    name: 'Maroon groom sherwani',
    category: 'Couture',
    group: 'Sherwani',
    colour: 'Maroon',
    fabric: 'Silk with gold buttons',
    description: 'Maroon sherwani with gold buttons and a narrow stole, for the groom.',
    rentPaise: 480000,
    depositPaise: 1800000,
    image: '/landing/look-sherwani-maroon.jpg',
    audience: 'men',
    occasions: ['Groom', 'Reception'],
    fresh: true,
  },
  {
    id: 'sherwani-sand',
    name: 'Sand guest sherwani',
    category: 'Couture',
    group: 'Sherwani',
    colour: 'Sand',
    fabric: 'Silk',
    description: 'Sand sherwani with a narrow collar, for sangeet and haldi.',
    rentPaise: 360000,
    depositPaise: 1400000,
    image: '/landing/look-sherwani-sand.jpg',
    audience: 'men',
    occasions: ['Sangeet', 'Haldi'],
    fresh: false,
  },
  {
    id: 'bandhgala-ivory',
    name: 'Ivory bandhgala set',
    category: 'Couture',
    group: 'Bandhgala',
    colour: 'Ivory',
    fabric: 'Textured silk',
    description: 'Ivory bandhgala set with a closed collar, for reception.',
    rentPaise: 340000,
    depositPaise: 1200000,
    image: '/landing/look-bandhgala-ivory.jpg',
    audience: 'men',
    occasions: ['Reception', 'Groom'],
    fresh: true,
  },
  {
    id: 'bandhgala-navy',
    name: 'Navy bandhgala set',
    category: 'Couture',
    group: 'Bandhgala',
    colour: 'Navy',
    fabric: 'Wool silk',
    description: 'Navy bandhgala with a straight trouser, for evening.',
    rentPaise: 360000,
    depositPaise: 1400000,
    image: '/landing/look-bandhgala-navy.jpg',
    audience: 'men',
    occasions: ['Evening'],
    fresh: false,
  },
  {
    id: 'bandhgala-sand',
    name: 'Sand bandhgala set',
    category: 'Couture',
    group: 'Bandhgala',
    colour: 'Sand',
    fabric: 'Linen silk',
    description: 'Sand bandhgala set for cocktail and haldi afternoons.',
    rentPaise: 320000,
    depositPaise: 1200000,
    image: '/landing/look-bandhgala-sand.jpg',
    audience: 'men',
    occasions: ['Cocktail', 'Haldi'],
    fresh: false,
  },
  {
    id: 'haldi',
    name: 'Marigold haldi lehenga',
    category: 'Couture',
    group: 'Lehenga',
    colour: 'Marigold',
    fabric: 'Silk with light gold',
    description: 'Marigold lehenga with light gold embroidery, for haldi.',
    rentPaise: 440000,
    depositPaise: 1600000,
    image: '/landing/look-lehenga-haldi.jpg',
    audience: 'women',
    occasions: ['Haldi', 'Sangeet'],
    fresh: true,
  },
];

type Rule =
  | { kind: 'all' }
  | { kind: 'audience'; value: Look['audience'] }
  | { kind: 'group'; value: string }
  | { kind: 'occasion'; value: string }
  | { kind: 'fresh' };

export type Collection = { slug: string; title: string; rule: Rule };

export const COLLECTIONS: Collection[] = [
  { slug: 'new', title: 'New arrivals', rule: { kind: 'fresh' } },
  { slug: 'women', title: 'Women', rule: { kind: 'audience', value: 'women' } },
  { slug: 'men', title: 'Men', rule: { kind: 'audience', value: 'men' } },
  { slug: 'couture', title: 'Couture', rule: { kind: 'all' } },
  { slug: 'occasion', title: 'Occasion', rule: { kind: 'all' } },
  { slug: 'lehenga', title: 'Lehengas', rule: { kind: 'group', value: 'Lehenga' } },
  { slug: 'saree', title: 'Sarees', rule: { kind: 'group', value: 'Saree' } },
  { slug: 'fusion', title: 'Fusion wear', rule: { kind: 'group', value: 'Fusion' } },
  { slug: 'sherwani', title: 'Sherwani sets', rule: { kind: 'group', value: 'Sherwani' } },
  { slug: 'bandhgala', title: 'Bandhgala sets', rule: { kind: 'group', value: 'Bandhgala' } },
  { slug: 'bridal', title: 'Bridal', rule: { kind: 'occasion', value: 'Bridal' } },
  { slug: 'reception', title: 'Reception', rule: { kind: 'occasion', value: 'Reception' } },
  { slug: 'sangeet', title: 'Sangeet', rule: { kind: 'occasion', value: 'Sangeet' } },
  { slug: 'cocktail', title: 'Cocktail', rule: { kind: 'occasion', value: 'Cocktail' } },
  { slug: 'festive', title: 'Festive 2026', rule: { kind: 'occasion', value: 'Festive' } },
  { slug: 'groom', title: 'Groom', rule: { kind: 'occasion', value: 'Groom' } },
  { slug: 'evening', title: 'Evening', rule: { kind: 'occasion', value: 'Evening' } },
  { slug: 'haldi', title: 'Haldi & mehendi', rule: { kind: 'occasion', value: 'Haldi' } },
];

function matches(look: Look, rule: Rule) {
  if (rule.kind === 'all') return true;
  if (rule.kind === 'fresh') return look.fresh;
  if (rule.kind === 'audience') return look.audience === rule.value;
  if (rule.kind === 'group') return look.group === rule.value;
  return look.occasions.includes(rule.value);
}

export function getCollection(slug: string) {
  return COLLECTIONS.find((collection) => collection.slug === slug);
}

export function looksIn(slug: string, catalog: Look[] = LOOKS) {
  const collection = getCollection(slug);
  if (!collection) return [];
  return catalog.filter((look) => matches(look, collection.rule));
}

export function searchLooks(query: string, catalog: Look[] = LOOKS) {
  const needle = query.trim().toLowerCase();
  if (!needle) return catalog;
  return catalog.filter((look) =>
    [look.name, look.group, look.colour, look.fabric, look.category, look.audience, ...look.occasions]
      .join(' ')
      .toLowerCase()
      .includes(needle),
  );
}

export const inr = (paise: number) => `₹${(paise / 100).toLocaleString('en-IN')}`;

export function getLook(id: string, catalog: Look[] = LOOKS) {
  return catalog.find((look) => look.id === id);
}
