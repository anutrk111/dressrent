import Image from 'next/image';
import { SiteFooter } from '../../components/home-landing';
import { SiteHeader } from '../../components/site-header';

const PIECES = [
  { src: '/landing/owner-wardrobe.jpg', alt: 'Ivory lehenga, black saree and ivory sherwani in a home wardrobe', label: 'At home' },
  { src: '/landing/owner-saree.jpg', alt: 'Folded maroon silk saree with a gold border', label: 'The silk' },
  { src: '/landing/owner-bandhgala.jpg', alt: 'Navy bandhgala on a wooden hanger', label: 'The jacket' },
];

const WAYS = [
  {
    title: 'Keep it at home',
    body: 'The outfit stays with you. This request does not publish it.',
    src: '/landing/owner-step-home.jpg',
    alt: 'Ivory lehenga hanging alone in an open home wardrobe',
  },
  {
    title: 'One night out',
    body: 'On a night you are not wearing it, someone else can rent it for an occasion.',
    src: '/landing/owner-step-night.jpg',
    alt: 'The same ivory lehenga worn at an evening wedding courtyard',
  },
  {
    title: 'You earn',
    body: 'When that rental is settled, the earning comes back to you. Nothing is charged on this page.',
    src: '/landing/owner-step-earn.jpg',
    alt: 'Folded ivory lehenga and gold dupatta back on a teak bench at home',
  },
];

export default function ListYourClothes() {
  return (
    <div className="relative bg-white text-[#1c1c1c]">
      <SiteHeader />
      <main>
        <section className="relative min-h-[calc(100svh-6.25rem)] bg-[#1a1a1a] text-white">
          <Image
            src="/landing/owner-home-hero.jpg"
            alt="Ivory lehenga and a gold dupatta on a teak bench at home"
            fill
            priority
            sizes="100vw"
            className="object-cover object-[center_40%]"
          />
          <div className="pointer-events-none absolute inset-0 bg-gradient-to-r from-black/45 via-black/10 to-transparent" />
          <div className="absolute bottom-[14%] left-8 z-10 sm:left-16">
            <p className="text-[11px] tracking-[0.32em] uppercase">Raipur</p>
            <h1 className="mt-3 text-4xl leading-[0.95] font-light tracking-[0.12em] uppercase sm:text-6xl">
              <span className="block">Earn from home</span>
              <span className="mt-4 block text-[0.42em] tracking-[0.22em]">Your wardrobe</span>
            </h1>
            <a href="/partner/register" className="mt-8 inline-block bg-white px-7 py-3.5 text-[11px] tracking-[0.22em] text-[#1a1a1a] uppercase">
              Create account
            </a>
          </div>
        </section>
        <section className="grid grid-cols-1 sm:grid-cols-3" aria-label="Pieces you can list">
          {PIECES.map((piece) => (
            <figure key={piece.src} className="relative aspect-[3/4] overflow-hidden bg-[#111]">
              <Image src={piece.src} alt={piece.alt} fill sizes="(min-width: 640px) 33vw, 100vw" className="object-cover" />
              <div className="pointer-events-none absolute inset-0 bg-gradient-to-t from-black/55 via-transparent to-transparent" />
              <figcaption className="absolute inset-x-0 bottom-[12%] text-center text-[12px] tracking-[0.28em] text-white uppercase">{piece.label}</figcaption>
            </figure>
          ))}
        </section>
        <section className="scroll-mt-32 bg-white px-6 py-20" id="request">
          <div className="mx-auto max-w-6xl">
            <h2 className="font-[family-name:var(--font-display)] text-[2rem] font-medium tracking-[0.22em]">Partner with us</h2>
            <p className="mt-4 max-w-md text-sm leading-6 text-[#8a8a8a]">
              A piece you already keep at home can earn on the nights you are not wearing it. Create an account and tell the Raipur team about it. This sends a request. It does not publish the piece or take a payment.
            </p>
            <ol className="mt-12 grid gap-8 sm:grid-cols-3">
              {WAYS.map((way, index) => (
                <li key={way.title}>
                  <figure className="relative aspect-[4/3] overflow-hidden bg-[#f3f1ec]">
                    <Image src={way.src} alt={way.alt} fill sizes="(min-width: 640px) 30vw, 100vw" className="object-cover" />
                  </figure>
                  <p className="mt-4 text-[11px] tracking-[0.28em] text-[#9a9a9a]">0{index + 1}</p>
                  <h3 className="mt-2 font-[family-name:var(--font-display)] text-2xl">{way.title}</h3>
                  <p className="mt-2 text-sm leading-6 text-[#6b6b6b]">{way.body}</p>
                </li>
              ))}
            </ol>
            <a href="/partner/register" className="mt-16 inline-block bg-[#111] px-8 py-4 text-[12px] tracking-[0.18em] text-white uppercase">
              Create account
            </a>
          </div>
        </section>
      </main>
      <SiteFooter />
    </div>
  );
}
