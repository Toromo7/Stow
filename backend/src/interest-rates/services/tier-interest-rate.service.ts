import { Injectable, Logger, NotFoundException } from '@nestjs/common';
import { InjectRepository } from '@nestjs/typeorm';
import { Repository } from 'typeorm';
import { TierInterestRate } from '../entities/tier-interest-rate.entity';
import { UserBalanceTier } from '../entities/user-balance-tier.entity';
import { TierInterestRateHistory } from '../entities/tier-interest-rate-history.entity';
import { Balance } from '../../savings/entities/balance.entity';
import {
  TierInterestRateDto,
  UserTierDto,
  TierAdjustedRateDto,
  TierBenefitsComparisonDto,
  TierStatisticsDto,
} from '../dto/tier-interest-rate-response.dto';
import {
  CreateTierInterestRateDto,
  UpdateTierInterestRateDto,
} from '../dto/tier-interest-rate.dto';

/**
 * Service for managing tiered interest rates based on user balance.
 * Provides tier calculation, assignment, and rate adjustment logic.
 */
@Injectable()
export class TierInterestRateService {
  private readonly logger = new Logger(TierInterestRateService.name);

  constructor(
    @InjectRepository(TierInterestRate)
    private readonly tierRepository: Repository<TierInterestRate>,
    @InjectRepository(UserBalanceTier)
    private readonly userTierRepository: Repository<UserBalanceTier>,
    @InjectRepository(TierInterestRateHistory)
    private readonly historyRepository: Repository<TierInterestRateHistory>,
    @InjectRepository(Balance)
    private readonly balanceRepository: Repository<Balance>,
  ) {}

  // ============================================================================
  // TIER CONFIGURATION MANAGEMENT
  // ============================================================================

  /**
   * List all tier configurations, optionally filtered by active status.
   */
  async listTiers(activeOnly: boolean = false): Promise<TierInterestRate[]> {
    const query = this.tierRepository.createQueryBuilder('tier');

    if (activeOnly) {
      query.where('tier.is_active = :active', { active: true });
    }

    return query.orderBy('tier.tier_priority', 'ASC').getMany();
  }

  /**
   * Get a specific tier by ID.
   */
  async getTier(tierId: string): Promise<TierInterestRate> {
    const tier = await this.tierRepository.findOne({
      where: { id: tierId },
    });

    if (!tier) {
      throw new NotFoundException(`Tier ${tierId} not found`);
    }

    return tier;
  }

  /**
   * Create a new tier configuration.
   */
  async createTier(data: CreateTierInterestRateDto): Promise<TierInterestRate> {
    const tier = this.tierRepository.create({
      tier_name: data.tier_name,
      description: data.description,
      min_balance: data.min_balance,
      max_balance: data.max_balance ?? null,
      bonus_apy: data.bonus_apy.toString(),
      rate_multiplier: data.rate_multiplier.toString(),
      tier_priority: data.tier_priority,
      badge_color: data.badge_color ?? null,
      badge_icon: data.badge_icon ?? null,
      notes: data.notes ?? null,
      is_active: true,
    });

    const saved = await this.tierRepository.save(tier);
    this.logger.log(`Created new tier: ${saved.tier_name} (${saved.id})`);
    return saved;
  }

  /**
   * Update an existing tier configuration.
   */
  async updateTier(
    tierId: string,
    data: UpdateTierInterestRateDto,
  ): Promise<TierInterestRate> {
    const tier = await this.getTier(tierId);

    Object.assign(tier, {
      ...(data.tier_name && { tier_name: data.tier_name }),
      ...(data.description && { description: data.description }),
      ...(data.min_balance && { min_balance: data.min_balance }),
      ...(data.max_balance !== undefined && { max_balance: data.max_balance }),
      ...(data.bonus_apy !== undefined && {
        bonus_apy: data.bonus_apy.toString(),
      }),
      ...(data.rate_multiplier !== undefined && {
        rate_multiplier: data.rate_multiplier.toString(),
      }),
      ...(data.tier_priority !== undefined && {
        tier_priority: data.tier_priority,
      }),
      ...(data.is_active !== undefined && { is_active: data.is_active }),
      ...(data.badge_color !== undefined && { badge_color: data.badge_color }),
      ...(data.badge_icon !== undefined && { badge_icon: data.badge_icon }),
      ...(data.notes !== undefined && { notes: data.notes }),
    });

    const saved = await this.tierRepository.save(tier);
    this.logger.log(`Updated tier: ${saved.tier_name} (${saved.id})`);
    return saved;
  }

  /**
   * Delete a tier configuration.
   */
  async deleteTier(tierId: string): Promise<void> {
    const tier = await this.getTier(tierId);
    
    // Check if any users are in this tier
    const usersInTier = await this.userTierRepository.count({
      where: { tier_id: tierId },
    });

    if (usersInTier > 0) {
      this.logger.warn(
        `Tier ${tier.tier_name} has ${usersInTier} users, deactivating instead of deleting`,
      );
      tier.is_active = false;
      await this.tierRepository.save(tier);
    } else {
      await this.tierRepository.remove(tier);
      this.logger.log(`Deleted tier: ${tier.tier_name}`);
    }
  }

  // ============================================================================
  // TIER CALCULATION & ASSIGNMENT
  // ============================================================================

  /**
   * Determine the appropriate tier for a given balance.
   */
  async determineTierForBalance(balance: string): Promise<TierInterestRate> {
    const balanceNum = BigInt(balance);
    
    const tiers = await this.tierRepository.find({
      where: { is_active: true },
      order: { tier_priority: 'DESC' }, // Check highest priority first
    });

    if (tiers.length === 0) {
      throw new NotFoundException('No active tiers configured');
    }

    // Find the best matching tier
    for (const tier of tiers) {
      const minBalance = BigInt(tier.min_balance);
      const maxBalance = tier.max_balance ? BigInt(tier.max_balance) : null;

      if (balanceNum >= minBalance) {
        if (maxBalance === null || balanceNum <= maxBalance) {
          return tier;
        }
      }
    }

    // Default to lowest tier if no match
    return tiers[tiers.length - 1];
  }

  /**
   * Update or create a user's tier assignment based on their current balance.
   */
  async updateUserTier(userAccount: string): Promise<UserBalanceTier> {
    // Get user's current balance
    const balance = await this.balanceRepository.findOne({
      where: { account: userAccount },
    });

    const currentBalance = balance?.amount || '0';
    
    // Determine appropriate tier
    const appropriateTier = await this.determineTierForBalance(currentBalance);

    // Get existing tier assignment
    let userTier = await this.userTierRepository.findOne({
      where: { user_account: userAccount },
    });

    const isNewAssignment = !userTier;
    const tierChanged = userTier && userTier.tier_id !== appropriateTier.id;

    if (isNewAssignment) {
      // Create new tier assignment
      userTier = this.userTierRepository.create({
        user_account: userAccount,
        tier_id: appropriateTier.id,
        current_balance: currentBalance,
        effective_bonus_apy: appropriateTier.bonus_apy,
        effective_multiplier: appropriateTier.rate_multiplier,
        tier_reached_at: new Date(),
        previous_tier_id: null,
        days_in_tier: 0,
      });

      await this.userTierRepository.save(userTier);
      
      // Log history
      await this.logTierEvent({
        user_account: userAccount,
        tier_id: appropriateTier.id,
        tier_name: appropriateTier.tier_name,
        balance_at_calculation: currentBalance,
        base_rate: '0',
        tier_bonus_apy: appropriateTier.bonus_apy,
        tier_multiplier: appropriateTier.rate_multiplier,
        effective_apy: '0',
        event_type: 'tier_assignment',
        previous_tier_id: null,
        notes: 'Initial tier assignment',
      });

      this.logger.log(
        `Assigned ${userAccount} to tier ${appropriateTier.tier_name}`,
      );
    } else if (tierChanged) {
      // Update tier assignment
      const previousTierId = userTier.tier_id;
      
      userTier.previous_tier_id = previousTierId;
      userTier.tier_id = appropriateTier.id;
      userTier.current_balance = currentBalance;
      userTier.effective_bonus_apy = appropriateTier.bonus_apy;
      userTier.effective_multiplier = appropriateTier.rate_multiplier;
      userTier.tier_reached_at = new Date();
      userTier.days_in_tier = 0;

      await this.userTierRepository.save(userTier);

      // Determine if upgrade or downgrade
      const previousTier = await this.getTier(previousTierId);
      const eventType =
        appropriateTier.tier_priority > previousTier.tier_priority
          ? 'tier_upgrade'
          : 'tier_downgrade';

      // Log history
      await this.logTierEvent({
        user_account: userAccount,
        tier_id: appropriateTier.id,
        tier_name: appropriateTier.tier_name,
        balance_at_calculation: currentBalance,
        base_rate: '0',
        tier_bonus_apy: appropriateTier.bonus_apy,
        tier_multiplier: appropriateTier.rate_multiplier,
        effective_apy: '0',
        event_type: eventType,
        previous_tier_id: previousTierId,
        notes: `Changed from ${previousTier.tier_name} to ${appropriateTier.tier_name}`,
      });

      this.logger.log(
        `${eventType === 'tier_upgrade' ? 'Upgraded' : 'Downgraded'} ${userAccount} from ${previousTier.tier_name} to ${appropriateTier.tier_name}`,
      );
    } else {
      // Balance changed but tier didn't - just update balance
      userTier.current_balance = currentBalance;
      await this.userTierRepository.save(userTier);
    }

    return userTier;
  }

  /**
   * Get a user's current tier information.
   */
  async getUserTier(userAccount: string): Promise<UserTierDto> {
    let userTier = await this.userTierRepository.findOne({
      where: { user_account: userAccount },
      relations: ['tier'],
    });

    // If user doesn't have a tier yet, assign one
    if (!userTier) {
      userTier = await this.updateUserTier(userAccount);
      userTier = await this.userTierRepository.findOne({
        where: { user_account: userAccount },
        relations: ['tier'],
      });
    }

    if (!userTier) {
      throw new NotFoundException(`User tier not found for ${userAccount}`);
    }

    // Calculate days in tier
    const daysInTier = Math.floor(
      (Date.now() - userTier.tier_reached_at.getTime()) / (1000 * 60 * 60 * 24),
    );

    // Find next tier
    const nextTier = await this.getNextTier(userTier.tier);
    const balanceToNextTier = nextTier
      ? (BigInt(nextTier.min_balance) - BigInt(userTier.current_balance)).toString()
      : null;

    return {
      user_account: userTier.user_account,
      current_tier: this.mapToTierDto(userTier.tier),
      current_balance: userTier.current_balance,
      effective_bonus_apy: userTier.effective_bonus_apy,
      effective_multiplier: userTier.effective_multiplier,
      tier_reached_at: userTier.tier_reached_at,
      days_in_tier: daysInTier,
      next_tier: nextTier ? this.mapToTierDto(nextTier) : null,
      balance_to_next_tier: balanceToNextTier && BigInt(balanceToNextTier) > 0n ? balanceToNextTier : null,
    };
  }

  /**
   * Get the next higher tier (if available).
   */
  private async getNextTier(
    currentTier: TierInterestRate,
  ): Promise<TierInterestRate | null> {
    return this.tierRepository
      .createQueryBuilder('tier')
      .where('tier.is_active = :active', { active: true })
      .andWhere('tier.tier_priority > :priority', {
        priority: currentTier.tier_priority,
      })
      .orderBy('tier.tier_priority', 'ASC')
      .getOne();
  }

  // ============================================================================
  // RATE CALCULATION WITH TIER ADJUSTMENTS
  // ============================================================================

  /**
   * Calculate tier-adjusted interest rate for a user.
   */
  async calculateTierAdjustedRate(
    userAccount: string,
    baseApy: string,
  ): Promise<TierAdjustedRateDto> {
    const userTierInfo = await this.getUserTier(userAccount);
    
    const baseApyNum = Number(baseApy);
    const bonusApyNum = Number(userTierInfo.effective_bonus_apy);
    const multiplierNum = Number(userTierInfo.effective_multiplier);

    // Apply tier adjustments: (base_rate * multiplier) + bonus_apy
    const effectiveApy = (baseApyNum * multiplierNum + bonusApyNum).toFixed(4);

    // Log calculation
    await this.logTierEvent({
      user_account: userAccount,
      tier_id: userTierInfo.current_tier.id,
      tier_name: userTierInfo.current_tier.tier_name,
      balance_at_calculation: userTierInfo.current_balance,
      base_rate: baseApy,
      tier_bonus_apy: userTierInfo.effective_bonus_apy,
      tier_multiplier: userTierInfo.effective_multiplier,
      effective_apy: effectiveApy,
      event_type: 'rate_calculation',
      previous_tier_id: null,
      notes: 'Tier-adjusted rate calculation',
    });

    return {
      user_account: userAccount,
      base_apy: baseApy,
      tier_bonus_apy: userTierInfo.effective_bonus_apy,
      tier_multiplier: userTierInfo.effective_multiplier,
      effective_apy: effectiveApy,
      tier_name: userTierInfo.current_tier.tier_name,
      current_balance: userTierInfo.current_balance,
      calculated_at: new Date(),
    };
  }

  /**
   * Get tier benefits comparison for a user.
   */
  async getTierBenefitsComparison(
    userAccount: string,
    baseApy: number = 5.0,
  ): Promise<TierBenefitsComparisonDto> {
    const userTierInfo = await this.getUserTier(userAccount);
    const allTiers = await this.listTiers(true);

    const projectedApyByTier: Record<string, string> = {};

    for (const tier of allTiers) {
      const bonusApy = Number(tier.bonus_apy);
      const multiplier = Number(tier.rate_multiplier);
      const projectedApy = (baseApy * multiplier + bonusApy).toFixed(4);
      projectedApyByTier[tier.tier_name] = projectedApy;
    }

    return {
      user_account: userAccount,
      current_balance: userTierInfo.current_balance,
      current_tier: userTierInfo.current_tier,
      all_tiers: allTiers.map(this.mapToTierDto),
      projected_apy_by_tier: projectedApyByTier,
    };
  }

  // ============================================================================
  // STATISTICS & REPORTING
  // ============================================================================

  /**
   * Get tier statistics across all users.
   */
  async getTierStatistics(): Promise<TierStatisticsDto> {
    const allTiers = await this.listTiers(false);
    const activeTiers = allTiers.filter((t) => t.is_active);

    const totalUsersInTiers = await this.userTierRepository.count();

    // Count users per tier
    const usersPerTier: Record<string, number> = {};
    const averageBalancePerTier: Record<string, string> = {};

    for (const tier of allTiers) {
      const users = await this.userTierRepository.find({
        where: { tier_id: tier.id },
      });

      usersPerTier[tier.tier_name] = users.length;

      if (users.length > 0) {
        const totalBalance = users.reduce(
          (sum, u) => sum + BigInt(u.current_balance),
          0n,
        );
        const avgBalance = totalBalance / BigInt(users.length);
        averageBalancePerTier[tier.tier_name] = avgBalance.toString();
      } else {
        averageBalancePerTier[tier.tier_name] = '0';
      }
    }

    return {
      total_tiers: allTiers.length,
      active_tiers: activeTiers.length,
      total_users_in_tiers: totalUsersInTiers,
      users_per_tier: usersPerTier,
      average_balance_per_tier: averageBalancePerTier,
    };
  }

  /**
   * Get tier history for a user.
   */
  async getUserTierHistory(
    userAccount: string,
    limit: number = 50,
  ): Promise<TierInterestRateHistory[]> {
    return this.historyRepository.find({
      where: { user_account: userAccount },
      order: { created_at: 'DESC' },
      take: limit,
    });
  }

  // ============================================================================
  // HELPER METHODS
  // ============================================================================

  /**
   * Log a tier-related event to history.
   */
  private async logTierEvent(data: {
    user_account: string;
    tier_id: string;
    tier_name: string;
    balance_at_calculation: string;
    base_rate: string;
    tier_bonus_apy: string;
    tier_multiplier: string;
    effective_apy: string;
    event_type: string;
    previous_tier_id: string | null;
    notes: string | null;
  }): Promise<TierInterestRateHistory> {
    const history = this.historyRepository.create(data);
    return this.historyRepository.save(history);
  }

  /**
   * Map entity to DTO.
   */
  private mapToTierDto(tier: TierInterestRate): TierInterestRateDto {
    return {
      id: tier.id,
      tier_name: tier.tier_name,
      description: tier.description,
      min_balance: tier.min_balance,
      max_balance: tier.max_balance,
      bonus_apy: tier.bonus_apy,
      rate_multiplier: tier.rate_multiplier,
      tier_priority: tier.tier_priority,
      is_active: tier.is_active,
      badge_color: tier.badge_color,
      badge_icon: tier.badge_icon,
      notes: tier.notes,
      created_at: tier.created_at,
      updated_at: tier.updated_at,
    };
  }
}
