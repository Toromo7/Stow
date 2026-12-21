import {
  Entity,
  PrimaryGeneratedColumn,
  Column,
  CreateDateColumn,
  Index,
} from 'typeorm';

/**
 * Audit trail for tier changes and tier-adjusted interest calculations.
 * Tracks when users move between tiers and the rates they earned.
 */
@Entity('tier_interest_rate_history')
@Index(['user_account', 'created_at'])
@Index(['tier_id'])
export class TierInterestRateHistory {
  @PrimaryGeneratedColumn('uuid')
  id: string;

  /** Stellar account address */
  @Column({ type: 'varchar' })
  user_account: string;

  /** Tier ID at time of calculation */
  @Column({ type: 'uuid' })
  tier_id: string;

  /** Tier name at time of calculation */
  @Column({ type: 'varchar', length: 100 })
  tier_name: string;

  /** User's balance at calculation time (in stroops) */
  @Column({ type: 'varchar' })
  balance_at_calculation: string;

  /** Base interest rate (before tier bonus) */
  @Column({ type: 'numeric', precision: 10, scale: 4 })
  base_rate: string;

  /** Tier bonus APY applied */
  @Column({ type: 'numeric', precision: 10, scale: 4 })
  tier_bonus_apy: string;

  /** Tier multiplier applied */
  @Column({ type: 'numeric', precision: 10, scale: 4 })
  tier_multiplier: string;

  /** Final effective APY (after tier adjustments) */
  @Column({ type: 'numeric', precision: 10, scale: 4 })
  effective_apy: string;

  /** Event type: 'tier_upgrade', 'tier_downgrade', 'rate_calculation' */
  @Column({ type: 'varchar', length: 50 })
  event_type: string;

  /** Previous tier ID (if tier change event) */
  @Column({ type: 'uuid', nullable: true })
  previous_tier_id: string | null;

  /** Additional context or notes */
  @Column({ type: 'text', nullable: true })
  notes: string | null;

  @CreateDateColumn()
  created_at: Date;
}
