'use client';
import { useCart } from '../../lib/cart';
import { imgUrl } from '../../lib/api';
import { inr } from '../../lib/format';
import Link from 'next/link';
import Image from 'next/image';

export default function CartPage() {
  const { items, remove, clear, orderDays, setOrderDays } = useCart();
  const rental = items.reduce((s, i) => s + (orderDays === 8 ? i.product.rental_price_8day_paise : i.product.rental_price_4day_paise), 0);
  const deposit = items.reduce((s, i) => s + i.product.security_deposit_paise, 0);
  return (
    <section className="section">
      <h1>Your bag</h1>
      {items.length === 0 ? (
        <p className="muted">Bag is empty. <Link href="/catalog" className="btn sm" style={{ marginLeft: 8 }}>Browse rentals</Link></p>
      ) : (
        <>
          <div style={{ display: 'flex', gap: 8, alignItems: 'center', marginBottom: 14 }}>
            <span className="muted" style={{ fontSize: 13 }}>Rental window for entire order:</span>
            {[4, 8].map(d => <button key={d} className={`chip ${orderDays === d ? 'on' : ''}`} onClick={() => setOrderDays(d)}>{d} days</button>)}
          </div>
          <table className="cart-table">
            <thead><tr><th></th><th>Item</th><th>Size</th><th>Rent</th><th>Deposit</th><th /></tr></thead>
            <tbody>
              {items.map((i, idx) => (
                <tr key={idx}>
                  <td><Image src={imgUrl(i.product.thumbnail)} alt={i.product.name} width={64} height={84} unoptimized /></td>
                  <td>{i.product.name}</td>
                  <td>{i.size}</td>
                  <td>{inr(orderDays === 8 ? i.product.rental_price_8day_paise : i.product.rental_price_4day_paise)}</td>
                  <td>{inr(i.product.security_deposit_paise)}</td>
                  <td><button className="chip" onClick={() => remove(idx)}>Remove</button></td>
                </tr>
              ))}
            </tbody>
          </table>
          <div style={{ maxWidth: 360, marginLeft: 'auto', marginTop: 20 }}>
            <div className="summary-row"><span>Rental total ({orderDays}-day)</span><span>{inr(rental)}</span></div>
            <div className="summary-row"><span>Refundable deposits</span><span>{inr(deposit)}</span></div>
            <div className="summary-row total"><span>Payable now</span><span>{inr(rental + deposit)}</span></div>
            <p className="muted">Deposits are refunded after return + QC.</p>
            <Link href="/checkout" className="btn" style={{ display: 'block', textAlign: 'center', marginTop: 10 }}>Proceed to checkout</Link>
            <button className="chip" style={{ marginTop: 10 }} onClick={clear}>Clear bag</button>
          </div>
        </>
      )}
    </section>
  );
}
