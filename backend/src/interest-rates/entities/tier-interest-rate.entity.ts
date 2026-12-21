import {
  Entity,
  PrimaryGeneratedColumn,
  Column,
  CreateDateColumn,
  UpdateDateColumn,
  Index,
} from 'typeorm';

/**
 * Defines interest rate tiers based on balance thresholds.
 * Users with higher balances earn bonus APY on top of the base rate.
 */
@Entity('tier_interest_rates')
@Index(['is_active'])
@Index(['min_balance'])
export class TierInterestRate {
  @PrimaryGeneratedColumn('uuid')
  id: string;

  /** Tier name (e.g., "Bronze", "Silver", "Gold", "Platinum", "Diamond") */
  @Column({ type: 'varchar', length: 100 })
  tier_name: string;

  /** Tier description explaining benefits */
  @Column({ type: 'text' })
  description: string;

  /** Minimum balance (in stroops) required to qualify for this tier */
  @Column({ type: 'varchar' })
  min_balance: string;

  /** Maximum balance (in stroops) for this tier (null for unlimited) */
  @Column({ type: 'varchar', nullable: true })
  max_balance: string | null;

  /**
   * Bonus APY percentage added to base rate for this tier.
   * Example: 0.5 = adds 0.5% APY to base rate
   */
  @Column({ type: 'numeric', precision: 10, scale: 4, default: '0' })
  bonus_apy: string;

  /**
   * Multiplier applied to base rate for this tier.
   * Example: 1.1 = 110% of base rate (10% bonus)
   */
  @Column({ type: 'numeric', precision: 10, scale: 4, default: '1.0' })
  rate_multiplier: string;

  /** Priority/order for tier (higher = better tier) */
  @Column({ type: 'integer', default: 0 })
  tier_priority: number;

  /** Whether this tier is currently active */
  @Column({ type: 'boolean', default: true })
  is_active: boolean;

  /** Badge color for UI display (hex code) */
  @Column({ type: 'varchar', length: 7, nullable: true })
  badge_color: string | null;

  /** Icon or emoji for UI display */
  @Column({ type: 'varchar', length: 10, nullable: true })
  badge_icon: string | null;

  /** Additional notes about this tier */
  @Column({ type: 'text', nullable: true })
  notes: string | null;

  @CreateDateColumn()
  created_at: Date;

  @UpdateDateColumn()
  updated_at: Date;
}
