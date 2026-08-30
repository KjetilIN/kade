-- Reusable sample-value pools for seed generation.
-- Each init file runs as its own psql session, so these pools live in real
-- tables (not TEMP) under a dedicated schema, which is dropped by
-- 99_cleanup.sql once seeding is complete.

CREATE SCHEMA _gen;

CREATE TABLE _gen.first_names (name TEXT PRIMARY KEY);
INSERT INTO _gen.first_names (name) VALUES
    ('James'), ('Mary'), ('Robert'), ('Patricia'), ('John'), ('Jennifer'),
    ('Michael'), ('Linda'), ('David'), ('Elizabeth'), ('William'), ('Barbara'),
    ('Richard'), ('Susan'), ('Joseph'), ('Jessica'), ('Thomas'), ('Sarah'),
    ('Charles'), ('Karen'), ('Christopher'), ('Nancy'), ('Daniel'), ('Lisa'),
    ('Matthew'), ('Margaret'), ('Anthony'), ('Betty'), ('Mark'), ('Sandra'),
    ('Donald'), ('Ashley'), ('Steven'), ('Kimberly'), ('Paul'), ('Emily'),
    ('Andrew'), ('Donna'), ('Joshua'), ('Michelle'), ('Kenneth'), ('Carol'),
    ('Kevin'), ('Amanda'), ('Brian'), ('Melissa'), ('George'), ('Deborah'),
    ('Edward'), ('Stephanie'), ('Ronald'), ('Rebecca'), ('Timothy'), ('Laura'),
    ('Jason'), ('Sharon'), ('Jeffrey'), ('Cynthia'), ('Ryan'), ('Kathleen'),
    ('Jacob'), ('Amy'), ('Gary'), ('Angela'), ('Nicholas'), ('Shirley'),
    ('Eric'), ('Anna'), ('Jonathan'), ('Ruth'), ('Stephen'), ('Brenda'),
    ('Larry'), ('Pamela'), ('Justin'), ('Nicole'), ('Scott'), ('Katherine'),
    ('Brandon'), ('Samantha'), ('Benjamin'), ('Christine');

CREATE TABLE _gen.last_names (name TEXT PRIMARY KEY);
INSERT INTO _gen.last_names (name) VALUES
    ('Smith'), ('Johnson'), ('Williams'), ('Brown'), ('Jones'), ('Garcia'),
    ('Miller'), ('Davis'), ('Rodriguez'), ('Martinez'), ('Hernandez'), ('Lopez'),
    ('Gonzalez'), ('Wilson'), ('Anderson'), ('Thomas'), ('Taylor'), ('Moore'),
    ('Jackson'), ('Martin'), ('Lee'), ('Perez'), ('Thompson'), ('White'),
    ('Harris'), ('Sanchez'), ('Clark'), ('Ramirez'), ('Lewis'), ('Robinson'),
    ('Walker'), ('Young'), ('Allen'), ('King'), ('Wright'), ('Scott'),
    ('Torres'), ('Nguyen'), ('Hill'), ('Flores'), ('Green'), ('Adams'),
    ('Nelson'), ('Baker'), ('Hall'), ('Rivera'), ('Campbell'), ('Mitchell'),
    ('Carter'), ('Roberts'), ('Gomez'), ('Phillips'), ('Evans'), ('Turner'),
    ('Diaz'), ('Parker'), ('Cruz'), ('Edwards'), ('Collins'), ('Reyes'),
    ('Stewart'), ('Morris'), ('Morales'), ('Murphy'), ('Cook'), ('Rogers'),
    ('Gutierrez'), ('Ortiz'), ('Morgan'), ('Cooper'), ('Peterson'), ('Bailey'),
    ('Reed'), ('Kelly'), ('Howard'), ('Ramos'), ('Kim'), ('Cox'),
    ('Ward'), ('Richardson'), ('Watson'), ('Brooks');

CREATE TABLE _gen.streets (name TEXT PRIMARY KEY);
INSERT INTO _gen.streets (name) VALUES
    ('Maple Street'), ('Oak Avenue'), ('Pine Lane'), ('Cedar Court'),
    ('Elm Street'), ('Washington Avenue'), ('Lincoln Street'), ('Sunset Boulevard'),
    ('Highland Drive'), ('Park Avenue'), ('Main Street'), ('Chestnut Street'),
    ('Birch Road'), ('Willow Way'), ('Riverside Drive'), ('Hillcrest Avenue'),
    ('Meadow Lane'), ('Franklin Street'), ('Jefferson Avenue'), ('Ridge Road'),
    ('Spring Street'), ('Lakeview Drive'), ('Forest Avenue'), ('Sycamore Street'),
    ('Broadway'), ('Church Street'), ('Cherry Lane'), ('Magnolia Avenue'),
    ('Valley Road'), ('Country Club Drive');

-- city, state, and zip are stored together so a lookup by shared row index
-- never produces an impossible combination (e.g. a Texas zip in Ohio).
CREATE TABLE _gen.city_state_zip (
    id SERIAL PRIMARY KEY,
    city TEXT NOT NULL,
    state TEXT NOT NULL,
    zip TEXT NOT NULL
);
INSERT INTO _gen.city_state_zip (city, state, zip) VALUES
    ('Austin', 'TX', '78701'), ('Dallas', 'TX', '75201'), ('Houston', 'TX', '77002'),
    ('San Antonio', 'TX', '78205'), ('Denver', 'CO', '80202'), ('Boulder', 'CO', '80301'),
    ('Colorado Springs', 'CO', '80903'), ('Seattle', 'WA', '98101'), ('Tacoma', 'WA', '98402'),
    ('Spokane', 'WA', '99201'), ('Portland', 'OR', '97201'), ('Eugene', 'OR', '97401'),
    ('Salem', 'OR', '97301'), ('San Francisco', 'CA', '94103'), ('Los Angeles', 'CA', '90012'),
    ('San Diego', 'CA', '92101'), ('Sacramento', 'CA', '95814'), ('Fresno', 'CA', '93721'),
    ('Phoenix', 'AZ', '85004'), ('Tucson', 'AZ', '85701'), ('Mesa', 'AZ', '85201'),
    ('Chicago', 'IL', '60601'), ('Springfield', 'IL', '62701'), ('Naperville', 'IL', '60540'),
    ('New York', 'NY', '10001'), ('Buffalo', 'NY', '14202'), ('Albany', 'NY', '12207'),
    ('Boston', 'MA', '02108'), ('Worcester', 'MA', '01608'), ('Cambridge', 'MA', '02138'),
    ('Miami', 'FL', '33130'), ('Orlando', 'FL', '32801'), ('Tampa', 'FL', '33602'),
    ('Jacksonville', 'FL', '32202'), ('Atlanta', 'GA', '30303'), ('Savannah', 'GA', '31401'),
    ('Nashville', 'TN', '37203'), ('Memphis', 'TN', '38103'), ('Minneapolis', 'MN', '55401'),
    ('St. Paul', 'MN', '55102'), ('Detroit', 'MI', '48226'), ('Ann Arbor', 'MI', '48104'),
    ('Columbus', 'OH', '43215'), ('Cleveland', 'OH', '44113'), ('Cincinnati', 'OH', '45202'),
    ('Philadelphia', 'PA', '19102'), ('Pittsburgh', 'PA', '15222'), ('Charlotte', 'NC', '28202'),
    ('Raleigh', 'NC', '27601'), ('Salt Lake City', 'UT', '84101'), ('Las Vegas', 'NV', '89101');

CREATE TABLE _gen.review_phrases (sentiment TEXT NOT NULL, phrase TEXT NOT NULL);
INSERT INTO _gen.review_phrases (sentiment, phrase) VALUES
    ('positive', 'Absolutely love this product.'),
    ('positive', 'Exceeded my expectations in every way.'),
    ('positive', 'Great quality for the price.'),
    ('positive', 'Works perfectly and arrived fast.'),
    ('positive', 'Would definitely buy again.'),
    ('positive', 'Exactly what I was looking for.'),
    ('positive', 'Highly recommend to anyone considering it.'),
    ('positive', 'Solid build and looks even better in person.'),
    ('positive', 'Best purchase I have made this year.'),
    ('positive', 'Customer service and product both impressed me.'),
    ('neutral', 'Does what it says, nothing more.'),
    ('neutral', 'Decent for the price, but not amazing.'),
    ('neutral', 'It is fine, matches the description.'),
    ('neutral', 'Average quality, met my basic needs.'),
    ('neutral', 'Some minor issues but overall acceptable.'),
    ('neutral', 'Took a while to arrive but works okay.'),
    ('neutral', 'Not bad, though I expected a bit more.'),
    ('neutral', 'Gets the job done without any surprises.'),
    ('neutral', 'A reasonable option if you are on a budget.'),
    ('neutral', 'Middle of the road, would consider alternatives next time.'),
    ('negative', 'Broke after just a few uses.'),
    ('negative', 'Not as described, quite disappointed.'),
    ('negative', 'Poor quality for the price paid.'),
    ('negative', 'Arrived damaged and packaging was flimsy.'),
    ('negative', 'Would not recommend this to others.'),
    ('negative', 'Stopped working within a week.'),
    ('negative', 'Customer support was unhelpful when I reached out.'),
    ('negative', 'Feels cheaply made compared to photos.'),
    ('negative', 'Did not meet my expectations at all.'),
    ('negative', 'Regret this purchase, looking for a refund.');

-- Category price ranges must match the category names inserted in
-- 03_seed_categories_suppliers.sql.
CREATE TABLE _gen.category_price_range (
    category_name TEXT PRIMARY KEY,
    min_price NUMERIC(10, 2) NOT NULL,
    max_price NUMERIC(10, 2) NOT NULL
);
INSERT INTO _gen.category_price_range (category_name, min_price, max_price) VALUES
    ('Electronics', 15.00, 1200.00),
    ('Books', 5.00, 45.00),
    ('Clothing', 10.00, 150.00),
    ('Home & Kitchen', 8.00, 300.00),
    ('Toys & Games', 5.00, 80.00),
    ('Sports & Outdoors', 10.00, 400.00),
    ('Beauty & Personal Care', 4.00, 90.00),
    ('Grocery', 2.00, 25.00),
    ('Jewelry', 20.00, 3000.00),
    ('Automotive', 5.00, 500.00),
    ('Office Supplies', 2.00, 150.00),
    ('Pet Supplies', 5.00, 120.00),
    ('Health & Household', 3.00, 60.00),
    ('Furniture', 50.00, 2000.00);

CREATE TABLE _gen.tracking_prefix (carrier TEXT NOT NULL, prefix TEXT NOT NULL);
INSERT INTO _gen.tracking_prefix (carrier, prefix) VALUES
    ('UPS', '1Z'),
    ('FedEx', 'FX'),
    ('USPS', '94'),
    ('DHL', 'DH');
