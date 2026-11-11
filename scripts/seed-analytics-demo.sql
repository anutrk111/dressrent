-- Demo analytics seed (DEVELOPMENT ONLY). Idempotent: skips work if the
-- 'Demo Rentals' partner exists. ~60 days of orders across 2 cities.
-- Run: psql "$DATABASE_URL" -f scripts/seed-analytics-demo.sql
DO $$
DECLARE
  p_ind uuid; p_bout uuid; p_comp uuid;
  city_a uuid; city_b uuid;
  cat uuid; agr uuid;
  u uuid; unit_rec record;
  i int; j int;
  q uuid; s uuid; o uuid; pay uuid; it uuid; vis uuid; sl uuid;
  units uuid[] := '{}';
  owners uuid[] := '{}';
  days int; rent bigint; amt bigint;
  st uuid;
BEGIN
  IF EXISTS (SELECT 1 FROM partner_profiles WHERE display_name = 'Demo Rentals') THEN
    RAISE NOTICE 'demo analytics data already present — skipping';
    RETURN;
  END IF;

  SELECT id INTO city_a FROM cities LIMIT 1;
  INSERT INTO cities (name,timezone,active) VALUES ('DemoPune','Asia/Kolkata',true)
    ON CONFLICT DO NOTHING RETURNING id INTO city_b;
  IF city_b IS NULL THEN SELECT id INTO city_b FROM cities WHERE name='DemoPune'; END IF;
  SELECT id INTO cat FROM categories LIMIT 1;
  SELECT id INTO agr FROM agreement_versions LIMIT 1;

  INSERT INTO partner_profiles (type,display_name) VALUES ('INDIVIDUAL','Demo Asha') RETURNING id INTO p_ind;
  INSERT INTO partner_profiles (type,display_name) VALUES ('BOUTIQUE','Demo Boutique') RETURNING id INTO p_bout;
  INSERT INTO partner_profiles (type,display_name) VALUES ('COMPANY','Demo Rentals') RETURNING id INTO p_comp;
  owners := ARRAY[p_ind,p_bout,p_comp];

  INSERT INTO serviceable_pincodes (city_id,pincode,active) VALUES (city_a,'499999',true) ON CONFLICT DO NOTHING;
  INSERT INTO serviceable_pincodes (city_id,pincode,active) VALUES (city_b,'499999',true) ON CONFLICT DO NOTHING;

  -- 12 listings / 20 garment units spread across the 3 partners.
  FOR j IN 1..12 LOOP
    DECLARE
      owner uuid := owners[1 + ((j - 1) % 3)];
      appl uuid; lis uuid; off uuid; var uuid; gu uuid;
    BEGIN
      INSERT INTO listing_applications (partner_profile_id,category_id,submitted_by,state)
        VALUES (owner,cat,(SELECT id FROM users LIMIT 1),'APPROVED') RETURNING id INTO appl;
      INSERT INTO listings (application_id,partner_profile_id,category_id) VALUES (appl,owner,cat) RETURNING id INTO lis;
      INSERT INTO offers (application_id,rent_paise,deposit_paise,owner_share_bps,agreement_id,expires_at,state)
        VALUES (appl,8000,15000,6000,agr,now()+interval '1 year','ACCEPTED') RETURNING id INTO off;
      INSERT INTO listing_terms (listing_id,rent_paise,deposit_paise,owner_share_bps,agreement_id)
        VALUES (lis,8000,15000,6000,agr);
      INSERT INTO listing_commitments (listing_id,term_no,start_at,end_at,accepted_offer_id)
        VALUES (lis,1,now()-interval '60 days',now()+interval '1 year',off);
      INSERT INTO variants (listing_id,size_label) VALUES (lis,'M') RETURNING id INTO var;
      FOR i IN 1..CASE WHEN j <= 8 THEN 2 ELSE 1 END LOOP
        INSERT INTO garment_units (variant_id,serial,readiness,custody)
          VALUES (var,'DEMO-'||j||'-'||i,'READY','OWNER') RETURNING id INTO gu;
        units := units || gu;
      END LOOP;
    END;
  END LOOP;

  -- ~60 orders over 60 days; unit i gets order days i, i+20, i+40 (3/day ranges, no overlap).
  FOR i IN 1..array_length(units,1) LOOP
    FOR j IN 0..2 LOOP
      days := 2 + ((i + j) % 3);
      rent := 8000 * days;
      amt := rent + 15000;
      u := (SELECT id FROM users ORDER BY random() LIMIT 1);
      IF u IS NULL THEN
        INSERT INTO users (mobile) VALUES (concat('+91991', lpad(i::text||j::text, 6, '0'))) RETURNING id INTO u;
      END IF;
      INSERT INTO quotes (user_id,items,total_rent_paise,total_deposit_paise,expires_at,created_at)
        VALUES (u, jsonb_build_array(jsonb_build_object('unit_id',units[i],'rent_paise',rent,'deposit_paise',15000)),rent,15000,
                now(), now() - make_interval(days => (60 - (i-1) - j*20)) - interval '50 minutes')
        RETURNING id INTO q;
      INSERT INTO checkout_sessions (user_id,quote_id,agreement_version_id,state,hold_expires_at,created_at)
        VALUES (u,q,agr,'CONFIRMED',now(),now() - make_interval(days => (60 - (i-1) - j*20)) - interval '40 minutes')
        RETURNING id INTO s;
      INSERT INTO orders (order_ref,user_id,checkout_session_id,state,created_at)
        VALUES ('DEMO-'||i||'-'||j,u,s,'CONFIRMED',now() - make_interval(days => (60 - (i-1) - j*20)) - interval '30 minutes')
        RETURNING id INTO o;
      -- delivery visit in alternating cities → city attribution works
      INSERT INTO slot_instances (city_id,kind,slot_range,capacity)
        VALUES (CASE WHEN i % 2 = 0 THEN city_b ELSE city_a END,'DELIVERY',
                tstzrange(now()-make_interval(days=>(60 - (i-1) - j*20))+interval '1 day',now()-make_interval(days=>(60 - (i-1) - j*20))+interval '3 hours' + make_interval(days=>1)),2)
        RETURNING id INTO sl;
      INSERT INTO visits (slot_id,kind,address_key)
        VALUES (sl,'DELIVERY','demo-addr') RETURNING id INTO vis;
      INSERT INTO order_items (order_id,unit_id,delivery_visit_id,rental_range,occupied_range,rent_paise,deposit_paise,state)
        VALUES (o,units[i],vis,
                tstzrange(now()-make_interval(days=>(60 - (i-1) - j*20))+interval '1 day',now()-make_interval(days=>(60 - (i-1) - j*20))+make_interval(days=>1+days),'[)'),
                tstzrange(now()-make_interval(days=>(60 - (i-1) - j*20)),now()-make_interval(days=>(60 - (i-1) - j*20))+make_interval(days=>2+days),'[)'),
                rent,15000,'SETTLED')
        RETURNING id INTO it;
      INSERT INTO unit_occupancy (unit_id,kind,occupied_range,state,holder_id)
        VALUES (units[i],'RESERVATION',
                tstzrange(now()-make_interval(days=>(60 - (i-1) - j*20)),now()-make_interval(days=>(60 - (i-1) - j*20))+make_interval(days=>2+days),'[)'),
                'CONFIRMED',s);
      INSERT INTO payments (checkout_session_id,order_id,amount_paise,state,verified_by,captured_at,created_at)
        VALUES (s,o,amt,'CAPTURED','EVENT',
                now()-make_interval(days=>(60 - (i-1) - j*20)),
                now()-make_interval(days=>(60 - (i-1) - j*20)) - interval '20 minutes')
        RETURNING id INTO pay;
      INSERT INTO payment_allocations (payment_id,order_item_id,component,allocated_paise,item_index) VALUES
        (pay,it,'RENT',rent,0),(pay,it,'DEPOSIT',15000,0);
      -- ~1 in 8 items: cancelled + completed refund
      IF i % 8 = 0 AND j = 0 THEN
        UPDATE order_items SET state='CANCELLED' WHERE id=it;
        INSERT INTO cancellations (order_item_id,requested_by,created_at)
          VALUES (it,u,now()-make_interval(days=>(60 - (i-1) - j*20))+interval '2 days');
        INSERT INTO refund_requests (business_ref,payment_id,amount_paise,reason,state,created_at)
          VALUES ('DEMO-R-'||i,pay,amt,'demo cancel','COMPLETED',now()-make_interval(days=>(60 - (i-1) - j*20))+interval '3 days');
      ELSE
        -- settlement + sometimes payout
        INSERT INTO settlements (order_item_id,owner_id,owner_share_paise,company_share_paise,deductions_paise,owner_payable_paise,state,created_at)
          SELECT it, l.partner_profile_id, (rent*0.6)::bigint, (rent*0.4)::bigint, 0, (rent*0.6)::bigint,
                 CASE WHEN i % 5 = 0 THEN 'OPEN' ELSE 'PAID' END, now()-make_interval(days=>(60 - (i-1) - j*20))+interval '6 days'
          FROM garment_units gu JOIN variants vr ON vr.id=gu.variant_id JOIN listings l ON l.id=vr.listing_id
          WHERE gu.id=units[i]
          RETURNING id INTO st;
        BEGIN
          IF i % 3 = 0 THEN
            INSERT INTO payouts (business_ref,owner_id,settlement_id,amount_paise,state,created_at)
              SELECT 'DEMO-PO-'||i||'-'||j, owner_id, st, (rent*0.6)::bigint, 'COMPLETED', now()-make_interval(days=>(60 - (i-1) - j*20))+interval '8 days'
              FROM settlements WHERE id=st;
          END IF;
        END;
      END IF;
    END LOOP;
  END LOOP;

  -- 5 expired holds + 3 orphan quotes this month
  FOR i IN 1..5 LOOP
    u := (SELECT id FROM users ORDER BY random() LIMIT 1);
    INSERT INTO quotes (user_id,items,total_rent_paise,total_deposit_paise,expires_at,created_at)
      VALUES (u,'[]',0,0,now(),now()-make_interval(days=>i*2)) RETURNING id INTO q;
    INSERT INTO checkout_sessions (user_id,quote_id,agreement_version_id,state,hold_expires_at,created_at)
      VALUES (u,q,agr,'EXPIRED',now()-make_interval(days=>i*2)+interval '30 minutes',now()-make_interval(days=>i*2));
  END LOOP;
  FOR i IN 1..3 LOOP
    u := (SELECT id FROM users ORDER BY random() LIMIT 1);
    INSERT INTO quotes (user_id,items,total_rent_paise,total_deposit_paise,expires_at,created_at)
      VALUES (u,'[]',0,0,now(),now()-make_interval(days=>i));
  END LOOP;

  -- 6 try-on sessions on demo media.
  FOR i IN 1..6 LOOP
    u := (SELECT id FROM users ORDER BY random() LIMIT 1);
    DECLARE m uuid; l uuid;
    BEGIN
      INSERT INTO media_assets (owner_user_id,purpose,storage_key,classification,state)
        VALUES (u,'TRYON','demo-media-'||i,'PUBLIC','FINALIZED') RETURNING id INTO m;
      SELECT l.id INTO l FROM listings l JOIN partner_profiles pp ON pp.id=l.partner_profile_id
        WHERE pp.display_name LIKE 'Demo%' LIMIT 1;
      INSERT INTO tryon_sessions (user_id,source_media_id,listing_id,state,created_at)
        VALUES (u,m,l,'RENDERED',now()-make_interval(days=>i*3));
    END;
  END LOOP;
END $$;
