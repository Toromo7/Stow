-- Seed data for tier interest rates
-- Creates 5 balance-based tiers: Starter, Bronze, Silver, Gold, and Platinum

-- Starter Tier (0 - 100 XLM / 0 - 1,000,000,000 stroops)
INSERT INTO tier_interest_rates (
  id,
  tier_name,
  description,
  min_balance,
  max_balance,
  bonus_apy,
  rate_multiplier,
  tier_priority,
  is_active,
  badge_color,
  badge_icon,
  notes
) VALUES (
  gen_random_uuid(),
  'Starter',
  'Entry-level tier for new savers. Start earning interest on any balance.',
  '0',
  '1000000000',
  '0.0',
  '1.0',
  1,
  true,
  '#9CA3AF',
  '🌱',
  'No bonus - base rate applies'
);

-- Bronze Tier (100 - 1,000 XLM / 1,000,000,000 - 10,000,000,000 stroops)
INSERT INTO tier_interest_rates (
  id,
  tier_name,
  description,
  min_balance,
  max_balance,
  bonus_apy,
  rate_multiplier,
  tier_priority,
  is_active,
  badge_color,
  badge_icon,
  notes
) VALUES (
  gen_random_uuid(),
  'Bronze',
  'Bronze tier savers earn a 0.25% bonus APY on top of the base rate.',
  '1000000001',
  '10000000000',
  '0.25',
  '1.0',
  2,
  true,
  '#CD7F32',
  '🥉',
  'Small bonus for consistent savers'
);

-- Silver Tier (1,000 - 10,000 XLM / 10,000,000,000 - 100,000,000,000 stroops)
INSERT INTO tier_interest_rates (
  id,
  tier_name,
  description,
  min_balance,
  max_balance,
  bonus_apy,
  rate_multiplier,
  tier_priority,
  is_active,
  badge_color,
  badge_icon,
  notes
) VALUES (
  gen_random_uuid(),
  'Silver',
  'Silver tier savers earn a 0.5% bonus APY plus 1.05x rate multiplier.',
  '10000000001',
  '100000000000',
  '0.5',
  '1.05',
  3,
  true,
  '#C0C0C0',
  '🥈',
  'Growing savers get better rates'
);

-- Gold Tier (10,000 - 100,000 XLM / 100,000,000,000 - 1,000,000,000,000 stroops)
INSERT INTO tier_interest_rates (
  id,
  tier_name,
  description,
  min_balance,
  max_balance,
  bonus_apy,
  rate_multiplier,
  tier_priority,
  is_active,
  badge_color,
  badge_icon,
  notes
) VALUES (
  gen_random_uuid(),
  'Gold',
  'Gold tier savers earn a 1.0% bonus APY plus 1.1x rate multiplier for excellent rates.',
  '100000000001',
  '1000000000000',
  '1.0',
  '1.1',
  4,
  true,
  '#FFD700',
  '🥇',
  'Premium tier with significant rate boost'
);

-- Platinum Tier (100,000+ XLM / 1,000,000,000,000+ stroops)
INSERT INTO tier_interest_rates (
  id,
  tier_name,
  description,
  min_balance,
  max_balance,
  bonus_apy,
  rate_multiplier,
  tier_priority,
  is_active,
  badge_color,
  badge_icon,
  notes
) VALUES (
  gen_random_uuid(),
  'Platinum',
  'Platinum tier is our highest tier. Earn 2.0% bonus APY plus 1.15x rate multiplier for maximum returns.',
  '1000000000001',
  NULL,
  '2.0',
  '1.15',
  5,
  true,
  '#E5E4E2',
  '💎',
  'Elite tier for high-value depositors'
);

-- Verification query
SELECT 
  tier_name,
  min_balance,
  max_balance,
  bonus_apy,
  rate_multiplier,
  tier_priority,
  badge_icon
FROM tier_interest_rates
ORDER BY tier_priority ASC;

-- Example tier calculations
-- Base rate: 5.0% APY
-- 
-- Starter (0-100 XLM): 5.0% APY (base only)
-- Bronze (100-1K XLM): 5.25% APY (5.0 * 1.0 + 0.25)
-- Silver (1K-10K XLM): 5.75% APY (5.0 * 1.05 + 0.5)
-- Gold (10K-100K XLM): 6.5% APY (5.0 * 1.1 + 1.0)
-- Platinum (100K+ XLM): 7.75% APY (5.0 * 1.15 + 2.0)
