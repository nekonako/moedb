-- Demo data untuk adapter MySQL/MariaDB di moedb.
-- Load: docker exec -i moedb-smoke-mysql mysql -uroot -psecret < mysql_demo.sql
-- Koneksi di aplikasi: host 127.0.0.1, port 3306, user root, password secret,
-- database demodb.

CREATE DATABASE IF NOT EXISTS demodb
  DEFAULT CHARACTER SET utf8mb4;
USE demodb;

DROP TABLE IF EXISTS order_items;
DROP TABLE IF EXISTS orders;
DROP TABLE IF EXISTS products;
DROP TABLE IF EXISTS categories;
DROP TABLE IF EXISTS customers;

CREATE TABLE customers (
  id          INT AUTO_INCREMENT PRIMARY KEY,
  name        VARCHAR(100)  NOT NULL,
  email       VARCHAR(150)  NOT NULL UNIQUE,
  age         TINYINT UNSIGNED,
  balance     DECIMAL(10,2) NOT NULL DEFAULT 0,
  vip_since   DATE,
  signup_at   DATETIME      NOT NULL,
  is_active   BOOLEAN       NOT NULL DEFAULT TRUE,
  notes       TEXT
) ENGINE=InnoDB;

CREATE TABLE categories (
  id   INT AUTO_INCREMENT PRIMARY KEY,
  name VARCHAR(80) NOT NULL,
  slug VARCHAR(80) NOT NULL UNIQUE
) ENGINE=InnoDB;

CREATE TABLE products (
  id          INT AUTO_INCREMENT PRIMARY KEY,
  name        VARCHAR(150)  NOT NULL,
  category_id INT           NOT NULL,
  price       DECIMAL(10,2) NOT NULL,
  stock       INT           NOT NULL DEFAULT 0,
  rating      FLOAT,
  attrs       JSON,
  CONSTRAINT fk_products_category FOREIGN KEY (category_id)
    REFERENCES categories (id)
) ENGINE=InnoDB;

CREATE TABLE orders (
  id          INT AUTO_INCREMENT PRIMARY KEY,
  customer_id INT           NOT NULL,
  created_at  DATETIME      NOT NULL,
  status      VARCHAR(20)   NOT NULL,
  total       DECIMAL(10,2) NOT NULL,
  CONSTRAINT fk_orders_customer FOREIGN KEY (customer_id)
    REFERENCES customers (id)
) ENGINE=InnoDB;

CREATE TABLE order_items (
  order_id   INT           NOT NULL,
  product_id INT           NOT NULL,
  qty        INT           NOT NULL,
  unit_price DECIMAL(10,2) NOT NULL,
  PRIMARY KEY (order_id, product_id),
  CONSTRAINT fk_items_order   FOREIGN KEY (order_id)   REFERENCES orders (id),
  CONSTRAINT fk_items_product FOREIGN KEY (product_id) REFERENCES products (id)
) ENGINE=InnoDB;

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
