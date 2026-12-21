-- Demo data untuk adapter SQLite di moedb.
-- Build ulang: rm -f demo.db && sqlite3 demo.db < sqlite_demo.sql
-- Koneksi di aplikasi: isi nama bebas (mis. "Demo SQLite"),
-- path file = test/seed/demo.db (adapter moedb menyalakan foreign_keys=ON).

PRAGMA foreign_keys = ON;

DROP TABLE IF EXISTS order_items;
DROP TABLE IF EXISTS orders;
DROP TABLE IF EXISTS products;
DROP TABLE IF EXISTS categories;
DROP TABLE IF EXISTS customers;
DROP VIEW IF EXISTS v_order_summary;

CREATE TABLE customers (
  id          INTEGER PRIMARY KEY AUTOINCREMENT,
  name        TEXT    NOT NULL,
  email       TEXT    NOT NULL UNIQUE,
  age         INTEGER,
  balance     NUMERIC NOT NULL DEFAULT 0,
  vip_since   TEXT,              -- 'YYYY-MM-DD'
  signup_at   TEXT    NOT NULL,  -- 'YYYY-MM-DD HH:MM:SS'
  is_active   INTEGER NOT NULL DEFAULT 1,
  notes       TEXT
);

CREATE TABLE categories (
  id   INTEGER PRIMARY KEY AUTOINCREMENT,
  name TEXT NOT NULL,
  slug TEXT NOT NULL UNIQUE
);

CREATE TABLE products (
  id          INTEGER PRIMARY KEY AUTOINCREMENT,
  name        TEXT    NOT NULL,
  category_id INTEGER NOT NULL REFERENCES categories (id),
  price       NUMERIC NOT NULL,
  stock       INTEGER NOT NULL DEFAULT 0,
  rating      REAL,
  attrs       TEXT             -- JSON disimpan sebagai teks
);

CREATE TABLE orders (
  id          INTEGER PRIMARY KEY AUTOINCREMENT,
  customer_id INTEGER NOT NULL REFERENCES customers (id),
  created_at  TEXT    NOT NULL,
  status      TEXT    NOT NULL,
  total       NUMERIC NOT NULL
);

CREATE TABLE order_items (
  order_id   INTEGER NOT NULL REFERENCES orders (id),
  product_id INTEGER NOT NULL REFERENCES products (id),
  qty        INTEGER NOT NULL,
  unit_price NUMERIC NOT NULL,
  PRIMARY KEY (order_id, product_id)
);

CREATE INDEX idx_orders_customer ON orders (customer_id);
CREATE INDEX idx_products_category ON products (category_id);

CREATE VIEW v_order_summary AS
SELECT o.id AS order_id,
       c.name AS customer,
       o.status,
       o.total,
       o.created_at
FROM orders o
JOIN customers c ON c.id = o.customer_id;

INSERT INTO customers (name, email, age, balance, vip_since, signup_at, is_active, notes) VALUES
('Andi Wijaya',    'andi@mail.com',  28,  1250.50, '2023-05-14', '2022-11-03 09:12:00', 1, 'Pelanggan langganan'),
('Rina Kartika',   'rina@mail.com',  34,  8900.00, '2021-02-01', '2020-06-15 18:40:00', 1, 'VIP - diskon 10%'),
('Budi Santoso',   'budi@mail.com',  45,   320.75, NULL,         '2023-01-09 07:05:00', 0, NULL),
('Citra Lestari',  'citra@mail.com', 22,     0.00, '2024-03-20', '2024-03-18 21:30:00', 1, 'Mahasiswa'),
('David Chen',     'david@mail.com', 51, 15430.20, '2019-08-08', '2019-08-01 12:00:00', 1, 'Korporat'),
('Eka Putri',      'eka@mail.com',   30,    76.40, NULL,         '2025-12-01 10:10:00', 1, NULL);

INSERT INTO categories (name, slug) VALUES
('Elektronik',     'elektronik'),
('Rumah Tangga',   'rumah-tangga'),
('Fashion',        'fashion'),
('Olahraga',       'olahraga');

INSERT INTO products (name, category_id, price, stock, rating, attrs) VALUES
('Headphone Wireless X2',   1,  499.00, 120, 4.5, '{"warna": "hitam", "garansi": "2 tahun", "bluetooth": "5.3"}'),
('Mechanical Keyboard K87', 1,  850.50,  45, 4.8, '{"switch": "red", "rgb": true, "layout": "US"}'),
('Rice Cooker ARC-50',      2,  725.00,  30, 4.2, '{"kapasitas": "1.8L", "low_sugar": false}'),
('Vacuum Cleaner V10',      2, 2199.00,   8, 4.6, '{"daya": "450W", "filter": "hepa"}'),
('Kaos Polos Premium',      3,   89.99, 500, 4.0, '{"bahan": "katun", "ukuran": ["S", "M", "L", "XL"]}'),
('Sepatu Lari Tempo',       3,  640.00,  15, 4.4, '{"berat": "250g", "drop": "8mm"}'),
('Matras Yoga 10mm',        4,  149.50, 200, 4.7, '{"tebal": "10mm", "material": "TPE"}'),
('Dumbbell Set 20kg',       4,  385.00,  22, 4.1, '{"material": "cast iron"}');

INSERT INTO orders (customer_id, created_at, status, total) VALUES
(1, '2024-12-01 10:15:00', 'selesai',    588.99),
(2, '2025-01-20 14:22:00', 'dikirim',   1149.50),
(4, '2025-02-14 20:03:00', 'diproses',   640.00),
(5, '2025-03-05 09:47:00', 'selesai',   2584.00),
(1, '2025-11-11 23:59:00', 'menunggu',   725.00),
(3, '2025-12-20 08:12:00', 'dibatalkan', 419.47);

INSERT INTO order_items (order_id, product_id, qty, unit_price) VALUES
(1, 1, 1,  499.00),
(1, 5, 1,   89.99),
(2, 2, 1,  850.50),
(2, 7, 2,  149.50),
(3, 6, 1,  640.00),
(4, 4, 1, 2199.00),
(4, 8, 1,  385.00),
(5, 3, 1,  725.00),
(6, 5, 3,   89.99),
(6, 7, 1,  149.50);
