-- ============================================================
-- Diagram : E-commerce
-- DBMS    : PostgreSQL 18+
-- ============================================================

DROP TABLE IF EXISTS employees CASCADE;
DROP TABLE IF EXISTS customer_profiles CASCADE;
DROP TABLE IF EXISTS sales.order_items CASCADE;
DROP TABLE IF EXISTS catalog.products CASCADE;
DROP TABLE IF EXISTS sales.orders CASCADE;
DROP TABLE IF EXISTS addresses CASCADE;
DROP TABLE IF EXISTS customers CASCADE;

CREATE SCHEMA IF NOT EXISTS catalog;
CREATE SCHEMA IF NOT EXISTS sales;

-- Table: customers
CREATE TABLE customers (
    id bigint GENERATED ALWAYS AS IDENTITY NOT NULL,
    email varchar(255) NOT NULL,
    full_name varchar(120) NOT NULL,
    created_at timestamptz DEFAULT now() NOT NULL,
    CONSTRAINT pk_customers PRIMARY KEY (id),
    CONSTRAINT ak_customers_email UNIQUE (email)
);

COMMENT ON TABLE customers IS 'Registered customers';

-- Table: addresses
CREATE TABLE addresses (
    id bigint GENERATED ALWAYS AS IDENTITY NOT NULL,
    street varchar(200) NOT NULL,
    city varchar(100) NOT NULL,
    country_code char(2) NOT NULL,
    customers_id bigint NOT NULL,
    CONSTRAINT pk_addresses PRIMARY KEY (id)
);

-- Table: sales.orders
CREATE TABLE sales.orders (
    id bigint GENERATED ALWAYS AS IDENTITY NOT NULL,
    status order_status NOT NULL,
    placed_at timestamptz NOT NULL,
    total numeric(12,2) NOT NULL,
    customers_id bigint NOT NULL,
    addresses_id bigint,
    CONSTRAINT pk_orders PRIMARY KEY (id),
    CONSTRAINT ck_orders_total CHECK (total >= 0)
);

CREATE INDEX ix_orders_status_placed ON sales.orders (status, placed_at DESC);

-- Table: catalog.products
CREATE TABLE catalog.products (
    id bigint GENERATED ALWAYS AS IDENTITY NOT NULL,
    sku varchar(40) NOT NULL,
    name varchar(200) NOT NULL,
    price numeric(10,2) NOT NULL,
    tags text[],
    attributes jsonb,
    CONSTRAINT pk_products PRIMARY KEY (id),
    CONSTRAINT ak_products_sku UNIQUE (sku)
);

CREATE INDEX ix_products_tags ON catalog.products USING gin (tags);
CREATE INDEX ix_products_lower_name ON catalog.products ((lower(name)));

-- Table: sales.order_items
CREATE TABLE sales.order_items (
    orders_id bigint NOT NULL,
    products_id bigint NOT NULL,
    quantity integer NOT NULL,
    unit_price numeric(10,2) NOT NULL,
    CONSTRAINT pk_order_items PRIMARY KEY (orders_id, products_id),
    CONSTRAINT ck_items_qty CHECK (quantity > 0)
);

-- Table: customer_profiles
CREATE TABLE customer_profiles (
    customers_id bigint NOT NULL,
    bio text,
    avatar bytea,
    CONSTRAINT pk_customer_profiles PRIMARY KEY (customers_id)
);

-- Table: employees
CREATE TABLE employees (
    id bigint GENERATED ALWAYS AS IDENTITY NOT NULL,
    name varchar(120) NOT NULL,
    manager_id bigint,
    CONSTRAINT pk_employees PRIMARY KEY (id)
);

-- Foreign keys
ALTER TABLE addresses ADD CONSTRAINT fk_addresses_customers FOREIGN KEY (customers_id)
    REFERENCES customers (id)
    ON DELETE CASCADE;

ALTER TABLE sales.orders ADD CONSTRAINT fk_orders_customers FOREIGN KEY (customers_id)
    REFERENCES customers (id);

ALTER TABLE sales.orders ADD CONSTRAINT fk_orders_addresses FOREIGN KEY (addresses_id)
    REFERENCES addresses (id)
    ON DELETE SET NULL;

ALTER TABLE sales.order_items ADD CONSTRAINT fk_order_items_orders FOREIGN KEY (orders_id)
    REFERENCES sales.orders (id)
    ON DELETE CASCADE;

ALTER TABLE sales.order_items ADD CONSTRAINT fk_order_items_products FOREIGN KEY (products_id)
    REFERENCES catalog.products (id);

ALTER TABLE customer_profiles ADD CONSTRAINT fk_customer_profiles_customers FOREIGN KEY (customers_id)
    REFERENCES customers (id);

ALTER TABLE employees ADD CONSTRAINT fk_employees_employees FOREIGN KEY (manager_id)
    REFERENCES employees (id);

