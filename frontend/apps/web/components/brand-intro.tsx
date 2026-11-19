'use client';
import { useLayoutEffect, useRef, useState } from 'react';

const HOLD_MS = 900;
const FLY_MS = 1200;

export function BrandIntro() {
  const markRef = useRef<HTMLDivElement>(null);
  const [on, setOn] = useState(true);
  const [flying, setFlying] = useState(false);
  const [transform, setTransform] = useState('translate(-50%, -50%)');

  useLayoutEffect(() => {
    let live = true;
    const previous = document.body.style.overflow;
    const finish = () => {
      if (!live) return;
      document.body.style.overflow = previous;
      document.documentElement.dataset.intro = 'done';
      window.dispatchEvent(new Event('outfix-intro-done'));
      setOn(false);
    };
    const reduce = window.matchMedia('(prefers-reduced-motion: reduce)').matches;
    if (reduce || performance.now() > 8000) {
      finish();
      return;
    }
    document.body.style.overflow = 'hidden';
    const startFly = () => {
      const mark = markRef.current;
      const target = document.querySelector('[data-brand-logo]');
      if (!mark || !(target instanceof HTMLElement)) {
        finish();
        return;
      }
      const from = mark.getBoundingClientRect();
      const to = target.getBoundingClientRect();
      const dx = to.left + to.width / 2 - (from.left + from.width / 2);
      const dy = to.top + to.height / 2 - (from.top + from.height / 2);
      const scale = to.width / from.width;
      setFlying(true);
      requestAnimationFrame(() => {
        requestAnimationFrame(() => {
          if (!live) return;
          setTransform(`translate(calc(-50% + ${dx}px), calc(-50% + ${dy}px)) scale(${scale})`);
        });
      });
    };
    const hold = window.setTimeout(startFly, HOLD_MS);
    const done = window.setTimeout(finish, HOLD_MS + FLY_MS);
    return () => {
      live = false;
      window.clearTimeout(hold);
      window.clearTimeout(done);
      document.body.style.overflow = previous;
    };
  }, []);

  if (!on) return null;

  return (
    <>
      <style>{`
        @keyframes outfix-cream { 0%, 40% { opacity: 1 } 100% { opacity: 0 } }
        @keyframes outfix-white { 0%, 42% { opacity: 0 } 100% { opacity: 1 } }
      `}</style>
      <div
        className="fixed inset-0 z-50 bg-[#f4efe6]"
        style={flying ? { animation: `outfix-cream ${FLY_MS}ms cubic-bezier(0.76, 0, 0.18, 1) forwards` } : undefined}
      />
      <div
        ref={markRef}
        className="fixed top-1/2 left-1/2 z-[60] w-[min(78vw,520px)]"
        style={{
          transform,
          transition: flying ? `transform ${FLY_MS}ms cubic-bezier(0.76, 0, 0.18, 1)` : undefined,
        }}
      >
        <img src="/brand/outfix-logo-black.png" alt="" className="h-auto w-full" />
        <img
          src="/brand/outfix-logo-white.png"
          alt="Outfix"
          className="absolute inset-0 h-auto w-full opacity-0"
          style={flying ? { animation: `outfix-white ${FLY_MS}ms cubic-bezier(0.76, 0, 0.18, 1) forwards` } : undefined}
        />
      </div>
    </>
  );
}
